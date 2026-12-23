//! Playback session storage with indexed lookups.
//!
//! Provides O(1) session lookups by (stream_id, speaker_ip) composite key
//! and by speaker_ip alone via a secondary index.

use std::sync::Arc;

use dashmap::{DashMap, DashSet};
use tokio::sync::{Mutex, OwnedMutexGuard};

use crate::sonos::utils::build_sonos_stream_uri;
use crate::stream::{same_stream, AudioCodec};

use super::regroup::OldGroup;

/// Composite key for playback sessions: (stream_id, speaker_ip).
/// Allows multiple speakers to receive the same stream (multi-group casting).
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub(crate) struct PlaybackSessionKey {
    pub stream_id: String,
    pub speaker_ip: String,
}

impl PlaybackSessionKey {
    pub fn new(stream_id: &str, speaker_ip: &str) -> Self {
        Self {
            stream_id: stream_id.to_string(),
            speaker_ip: speaker_ip.to_string(),
        }
    }
}

/// Role of a speaker in synchronized group playback.
///
/// When multiple speakers play the same stream, one becomes the coordinator
/// (receives actual stream URL) and others become slaves (sync to coordinator
/// via x-rincon protocol).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupRole {
    /// Coordinator receives the actual stream URL and controls playback timing.
    /// All slaves sync their playback to the coordinator.
    #[default]
    Coordinator,
    /// Slave joins the coordinator via x-rincon protocol for synchronized playback.
    /// Does not fetch the stream directly - follows coordinator's timing.
    Slave,
}

/// Tracks an active playback session linking a stream to a speaker.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackSession {
    /// The stream ID being played.
    pub stream_id: String,
    /// The speaker IP address receiving the stream.
    pub speaker_ip: String,
    /// The full URL the speaker is fetching audio from.
    /// For coordinators: the stream's base URL (`…/stream/{id}/live`), which
    /// `build_sonos_stream_uri` turns into the URI Sonos is given. A segmented
    /// PCM cast keeps this at the base URL for its whole life: the segment a
    /// speaker is on (`live.wav`, `live/1.wav`, …) is not session state, and
    /// every segment matches this URL by stream id (`stream::same_stream`), so
    /// a promotion that copies it starts the new coordinator on segment 0.
    /// For slaves: the x-rincon:{uuid} URI.
    pub stream_url: String,
    /// The codec being used (for Sonos URI formatting).
    pub codec: AudioCodec,
    /// Role in synchronized group playback.
    pub role: GroupRole,
    /// For slaves: the coordinator's IP address.
    /// For coordinators: None.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coordinator_ip: Option<String>,
    /// The coordinator's UUID (for cleanup operations).
    /// Set for both coordinators (self UUID) and slaves (coordinator UUID).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub coordinator_uuid: Option<String>,
    /// The Sonos group this room was in before the cast moved it, for putting
    /// it back when it leaves the cast. `None` for a room that stood alone.
    /// In memory only: never serialised.
    #[serde(skip)]
    pub(crate) old_group: Option<OldGroup>,
}

impl PlaybackSession {
    /// The URI the speaker was given for this session, as it reports it back
    /// in `CurrentTrackURI`: the stream URI Sonos is given for a coordinator,
    /// the `x-rincon:` URI for a slave.
    pub(crate) fn sonos_uri(&self) -> String {
        if self.stream_url.starts_with("x-rincon:") {
            self.stream_url.clone()
        } else {
            build_sonos_stream_uri(&self.stream_url, self.codec)
        }
    }
}

/// Result of starting playback on a single speaker.
/// Used for reporting per-speaker success/failure in multi-group casting.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackResult {
    /// IP address of the speaker.
    pub speaker_ip: String,
    /// Whether playback started successfully.
    pub success: bool,
    /// Stream URL the speaker is fetching (on success).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stream_url: Option<String>,
    /// Error message (on failure).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Indexed storage for playback sessions.
///
/// Provides O(1) lookups by composite key (stream_id, speaker_ip) and by
/// speaker_ip alone via a secondary index. The secondary index eliminates
/// linear scans that were previously needed to find sessions by IP.
///
/// Also owns the per-speaker start locks ([`Self::lock_speaker_start`]), which
/// live here because the invariant they protect — one speaker plays at most one
/// stream — is this store's invariant, and because every service that starts
/// playback already shares one store.
pub(crate) struct PlaybackSessionStore {
    /// Primary: (stream_id, speaker_ip) -> PlaybackSession
    sessions: DashMap<PlaybackSessionKey, PlaybackSession>,
    /// Secondary: speaker_ip -> PlaybackSessionKey (O(1) lookup)
    ip_index: DashMap<String, PlaybackSessionKey>,
    /// Per-speaker locks serialising the start sequence for one speaker.
    ///
    /// Keyed by speaker IP so unrelated speakers still start concurrently.
    /// Entries are pruned when the last holder releases them, so the map
    /// stays bounded by the number of in-flight starts.
    speaker_starts: DashMap<String, Arc<Mutex<()>>>,
    /// Speakers allowed to fetch a stream before their session exists.
    ///
    /// A start sends `play_uri` and only records the session once the speaker
    /// has acknowledged `Play` — but the speaker opens its HTTP fetch the moment
    /// it receives `Play`, so a purely session-derived allowlist would not yet
    /// contain it. Refusing there would be silent dead air, so the start
    /// sequence admits the pair for its whole duration (see
    /// [`Self::lock_speaker_start`]) and [`Self::allowed_reader_ips`] reads both.
    ///
    /// One entry per live [`SpeakerStartGuard`]. A guard holds the speaker's
    /// start lock for its whole life, so a speaker never has two admissions at
    /// once and no refcount is needed.
    pending_starts: DashSet<PlaybackSessionKey>,
    /// Speakers the companion is moving off the stream itself (a stop, a
    /// promotion, a put-back), counted per address so overlapping holders
    /// nest. A speaker it switches to its queue or out of a group reports a
    /// new track in a NOTIFY; while it is held here that is the companion's
    /// own doing, not the household changing the source (see
    /// [`Self::release`]).
    releasing: DashMap<String, usize>,
    /// Speakers the companion has switched from one of its own streams to
    /// another, mapped to the URI of the stream they were switched from.
    ///
    /// Sonos queues its NOTIFYs, so the one reporting the `Stop` sent for the
    /// old stream can land after the new stream's `Play` has been answered and
    /// its session recorded. That NOTIFY names the old stream, which is not
    /// the one now expected, and would otherwise read as the household taking
    /// the room. See [`Self::supersede`].
    ///
    /// Only a start switching a room between streams sets it. A cast ended by
    /// its own teardown (`SyncGroupManager::stop_streams`) leaves no mark: its
    /// rooms are switched to their queue last, and a late NOTIFY naming the
    /// queue cannot be told from the household choosing it by URI alone.
    superseded: DashMap<String, String>,
    /// Speakers the companion gave a stream to play that have not yet said
    /// they play it, mapped to the URL they were given. A STOPPED from one is
    /// the start, not a pause.
    starting: DashMap<String, String>,
}

/// Held while the companion moves speakers off a stream itself; see
/// [`PlaybackSessionStore::release`]. Withdraws its hold on drop.
pub(crate) struct ReleasingGuard<'a> {
    store: &'a PlaybackSessionStore,
    ips: Vec<String>,
}

impl Drop for ReleasingGuard<'_> {
    fn drop(&mut self) {
        for ip in &self.ips {
            if let dashmap::mapref::entry::Entry::Occupied(mut entry) =
                self.store.releasing.entry(ip.clone())
            {
                *entry.get_mut() -= 1;
                if *entry.get() == 0 {
                    entry.remove();
                }
            }
        }
    }
}

/// Held for the duration of one speaker's start sequence.
///
/// Releases the speaker's lock, withdraws the speaker's stream admission and
/// prunes both map entries on drop — including on early returns and error
/// paths — so neither map can grow without bound and a failed start leaves
/// nothing admitted.
pub(crate) struct SpeakerStartGuard<'a> {
    store: &'a PlaybackSessionStore,
    admission: PlaybackSessionKey,
    guard: Option<OwnedMutexGuard<()>>,
}

impl Drop for SpeakerStartGuard<'_> {
    fn drop(&mut self) {
        // Withdraw the admission *before* releasing the lock. A start already
        // waiting on this speaker acquires the lock the instant it is free and
        // admits itself under the same key; withdrawing afterwards would revoke
        // that new admission and leave its speaker refused.
        self.store.pending_starts.remove(&self.admission);

        // Then the mutex: the guard owns a strong reference, so the map's own
        // reference is the only one left when nobody is waiting.
        drop(self.guard.take());
        self.store
            .speaker_starts
            .remove_if(&self.admission.speaker_ip, |_, lock| {
                Arc::strong_count(lock) == 1
            });
    }
}

impl PlaybackSessionStore {
    /// Creates a new empty store.
    pub fn new() -> Self {
        Self {
            sessions: DashMap::new(),
            ip_index: DashMap::new(),
            speaker_starts: DashMap::new(),
            pending_starts: DashSet::new(),
            releasing: DashMap::new(),
            superseded: DashMap::new(),
            starting: DashMap::new(),
        }
    }

    /// Records that the companion is moving `session`'s speaker off that
    /// session's stream to give it another, so a NOTIFY that still names the
    /// old stream is known as the speaker reporting the switch late, not as a
    /// source change (see [`Self::is_superseded_echo`]).
    ///
    /// Call it after the old session is removed (removal clears the mark).
    /// The mark lasts until the speaker reports the stream it now has (see
    /// [`Self::clear_superseded`]), its session is removed, or the start
    /// fails.
    pub(crate) fn supersede(&self, session: &PlaybackSession) {
        self.superseded
            .insert(session.speaker_ip.clone(), session.sonos_uri());
    }

    /// Whether `current_uri`, reported by `speaker_ip`, names the stream the
    /// companion itself switched that speaker away from (see
    /// [`Self::supersede`]). Segments of that stream count as the stream.
    pub fn is_superseded_echo(&self, speaker_ip: &str, current_uri: &str) -> bool {
        self.superseded
            .get(speaker_ip)
            .is_some_and(|old| same_stream(current_uri, old.value()))
    }

    /// Forgets that `speaker_ip` was switched off another stream: it has
    /// reported the stream it has now, or no longer plays one of ours.
    pub(crate) fn clear_superseded(&self, speaker_ip: &str) {
        self.superseded.remove(speaker_ip);
    }

    /// Notes that `speaker_ip` is being given `stream_url` to play. Call it
    /// before the speaker is asked: it can say it plays before it answers.
    pub(crate) fn note_starting(&self, speaker_ip: &str, stream_url: &str) {
        self.starting
            .insert(speaker_ip.to_string(), stream_url.to_string());
    }

    /// Notes that `speaker_ip` plays, and `track` if it named one.
    pub(crate) fn note_playing(&self, speaker_ip: &str, track: Option<&str>) {
        self.starting.remove_if(speaker_ip, |_, given| {
            track.map_or(true, |track| same_stream(track, given))
        });
    }

    /// Whether `speaker_ip` was given `stream_url` and has yet to play it.
    pub(crate) fn is_starting(&self, speaker_ip: &str, stream_url: &str) -> bool {
        self.starting
            .get(speaker_ip)
            .is_some_and(|given| same_stream(&given, stream_url))
    }

    /// Marks `ips` as being moved off their stream by the companion itself,
    /// until the guard drops.
    ///
    /// A stop or promotion switches speakers to their queue, out of the
    /// cast's group or back into an old one, and each reports the new track
    /// in a NOTIFY that may land before its session is removed or updated.
    /// While held, [`Self::is_releasing`] is true for those speakers, so the
    /// source-change check ignores them: ending their sessions (and, for a
    /// coordinator, its followers' and the stream) would race the very
    /// teardown that caused the NOTIFY. Hold it until each speaker's session
    /// is removed or rewritten, so a late NOTIFY finds no stale expectation.
    pub(crate) fn release(&self, ips: impl IntoIterator<Item = String>) -> ReleasingGuard<'_> {
        let ips: Vec<String> = ips.into_iter().collect();
        for ip in &ips {
            *self.releasing.entry(ip.clone()).or_insert(0) += 1;
        }
        ReleasingGuard { store: self, ips }
    }

    /// Whether the companion is moving `speaker_ip` off its stream right now
    /// (see [`Self::release`]).
    pub fn is_releasing(&self, speaker_ip: &str) -> bool {
        self.releasing.contains_key(speaker_ip)
    }

    /// Acquires this speaker's start lock, waiting for any in-flight start.
    ///
    /// Two clients casting different tabs to the same speaker is expected and
    /// allowed — the later start wins. The lock only stops their
    /// find/stop/play/insert sequences from interleaving, which would let one
    /// client's stop land after the other's play (speaker silent while a
    /// session claims it is playing) and would report the two takeovers out of
    /// order. Every caller that starts playback on a speaker — standalone
    /// coordinator or sync-group slave — must hold it for that whole sequence.
    ///
    /// The lock is per speaker, never global, so starts on unrelated speakers
    /// stay concurrent. It is **not reentrant**: a caller already holding a
    /// speaker's guard must never call a path that locks the same speaker.
    ///
    /// The guard also admits `speaker_ip` as a reader of `stream_id` for as long
    /// as it is held, closing the window between `play_uri` and the session
    /// insert that follows it — see [`Self::allowed_reader_ips`].
    pub(crate) async fn lock_speaker_start<'a>(
        &'a self,
        stream_id: &str,
        speaker_ip: &str,
    ) -> SpeakerStartGuard<'a> {
        let lock = Arc::clone(
            self.speaker_starts
                .entry(speaker_ip.to_string())
                .or_default()
                .value(),
        );
        let guard = lock.lock_owned().await;

        let admission = PlaybackSessionKey::new(stream_id, speaker_ip);
        self.pending_starts.insert(admission.clone());

        SpeakerStartGuard {
            store: self,
            admission,
            guard: Some(guard),
        }
    }

    /// Every speaker address entitled to fetch `stream_id` over HTTP right now.
    ///
    /// Derived on each call rather than recorded when playback starts, so
    /// speakers joining, leaving, being taken over or being promoted need no
    /// extra bookkeeping and the answer is never stale.
    ///
    /// Includes slaves. A slave is joined with an `x-rincon:` URI and so should
    /// never fetch the URL itself, but including it costs nothing and covers
    /// coordinator promotion, which hands a slave the stream URL while its
    /// session still says `Slave`.
    ///
    /// Includes speakers whose start sequence is still in flight, which is what
    /// makes the list safe to enforce: a speaker fetches as soon as it receives
    /// `Play`, before the start records its session.
    pub fn allowed_reader_ips(&self, stream_id: &str) -> Vec<String> {
        let mut ips: Vec<String> = self.get_ips_for_stream(stream_id);
        for key in self.pending_starts.iter() {
            if key.stream_id == stream_id && !ips.contains(&key.speaker_ip) {
                ips.push(key.speaker_ip.clone());
            }
        }
        ips
    }

    /// Inserts a playback session.
    ///
    /// Maintains the ip_index — always points to the latest session for a given IP.
    /// If a session with the same composite key already existed, returns the old session.
    ///
    /// **Invariant (enforced here):** a speaker plays at most one stream, so the
    /// primary map may hold at most one session per speaker IP. If the index still
    /// points at a session on a *different* stream, that session is already dead and
    /// is dropped as part of this insert. Without that, the displaced entry would
    /// become a phantom: reachable by composite key but invisible to
    /// `get_by_speaker_ip`, `get_key_by_speaker_ip` and everything routed through
    /// them, so it would never be torn down.
    ///
    /// Both map writes happen while this speaker's index entry is held, so
    /// concurrent inserts for the same speaker cannot interleave and leave the two
    /// maps disagreeing. Callers that need the whole find/stop/play/insert sequence
    /// to be atomic must serialise it with [`Self::lock_speaker_start`].
    pub fn insert(&self, session: PlaybackSession) -> Option<PlaybackSession> {
        let key = PlaybackSessionKey::new(&session.stream_id, &session.speaker_ip);

        // Holding the index entry serialises same-speaker inserts. Lock order is
        // ip_index -> sessions, matching every other method that touches both.
        let mut index = self
            .ip_index
            .entry(session.speaker_ip.clone())
            .or_insert_with(|| key.clone());
        let displaced = std::mem::replace(&mut *index, key.clone());

        if displaced != key {
            // Speaker moved to a different stream without the old session being
            // removed first. Drop it here so it cannot linger unreachable.
            log::warn!(
                "Speaker {} switched from stream {} to {} with the old session still present - dropping it",
                session.speaker_ip,
                displaced.stream_id,
                session.stream_id
            );
            self.sessions.remove(&displaced);
        }

        let previous = self.sessions.insert(key, session);
        drop(index);
        previous
    }

    /// Removes a session by (stream_id, speaker_ip).
    ///
    /// Returns the removed session if it existed. Only removes the ip_index
    /// entry if the index points to this exact key (avoids removing a newer
    /// session's index entry).
    pub fn remove(&self, stream_id: &str, speaker_ip: &str) -> Option<PlaybackSession> {
        let key = PlaybackSessionKey::new(stream_id, speaker_ip);
        let removed = self.sessions.remove(&key).map(|(_, v)| v);
        if removed.is_some() {
            // Only remove ip_index if it still points to this key
            self.ip_index
                .remove_if(speaker_ip, |_, stored_key| *stored_key == key);
            self.clear_superseded(speaker_ip);
        }
        removed
    }

    /// Gets a session by (stream_id, speaker_ip).
    pub fn get(&self, stream_id: &str, speaker_ip: &str) -> Option<PlaybackSession> {
        let key = PlaybackSessionKey::new(stream_id, speaker_ip);
        self.sessions.get(&key).map(|r| r.value().clone())
    }

    /// Gets a session by speaker IP using the secondary index (O(1)).
    pub fn get_by_speaker_ip(&self, speaker_ip: &str) -> Option<PlaybackSession> {
        let key = self.ip_index.get(speaker_ip)?;
        self.sessions.get(key.value()).map(|r| r.value().clone())
    }

    /// Gets the session key for a speaker IP using the secondary index (O(1)).
    pub fn get_key_by_speaker_ip(&self, speaker_ip: &str) -> Option<PlaybackSessionKey> {
        self.ip_index.get(speaker_ip).map(|r| r.value().clone())
    }

    /// Gets all speaker IPs for a specific stream.
    pub fn get_ips_for_stream(&self, stream_id: &str) -> Vec<String> {
        self.sessions
            .iter()
            .filter(|r| r.key().stream_id == stream_id)
            .map(|r| r.key().speaker_ip.clone())
            .collect()
    }

    /// Gets all sessions for a specific stream.
    pub fn sessions_for_stream(&self, stream_id: &str) -> Vec<PlaybackSession> {
        self.sessions
            .iter()
            .filter(|r| r.key().stream_id == stream_id)
            .map(|r| r.value().clone())
            .collect()
    }

    /// Removes all sessions for a stream, returning the removed sessions.
    pub fn remove_all_for_stream(&self, stream_id: &str) -> Vec<PlaybackSession> {
        let keys: Vec<PlaybackSessionKey> = self
            .sessions
            .iter()
            .filter(|r| r.key().stream_id == stream_id)
            .map(|r| r.key().clone())
            .collect();

        let mut removed = Vec::with_capacity(keys.len());
        for key in keys {
            if let Some((_, session)) = self.sessions.remove(&key) {
                self.ip_index
                    .remove_if(&key.speaker_ip, |_, stored_key| *stored_key == key);
                self.clear_superseded(&key.speaker_ip);
                removed.push(session);
            }
        }
        removed
    }

    /// Checks if any sessions exist for a stream.
    pub fn has_sessions_for_stream(&self, stream_id: &str) -> bool {
        self.sessions.iter().any(|r| r.key().stream_id == stream_id)
    }

    /// Checks if a speaker is in a sync session.
    ///
    /// Returns `Some(true)` if the speaker is in a session with slaves,
    /// `Some(false)` if in a session with no slaves, `None` if not in any session.
    pub fn is_in_sync_session(&self, speaker_ip: &str) -> Option<bool> {
        let key = self.ip_index.get(speaker_ip)?;
        let stream_id = &key.value().stream_id;
        let has_slaves = self
            .sessions
            .iter()
            .any(|r| r.key().stream_id == *stream_id && r.value().role == GroupRole::Slave);
        Some(has_slaves)
    }

    /// Gets all slaves joined to a specific coordinator for a stream.
    pub fn get_slaves_for_coordinator(
        &self,
        stream_id: &str,
        coordinator_ip: &str,
    ) -> Vec<(PlaybackSessionKey, PlaybackSession)> {
        self.sessions
            .iter()
            .filter(|r| {
                r.key().stream_id == stream_id
                    && r.value().role == GroupRole::Slave
                    && r.value().coordinator_ip.as_deref() == Some(coordinator_ip)
            })
            .map(|r| (r.key().clone(), r.value().clone()))
            .collect()
    }

    /// Checks if any slaves exist for a stream.
    pub fn has_slaves_for_stream(&self, stream_id: &str) -> bool {
        self.sessions
            .iter()
            .any(|r| r.key().stream_id == stream_id && r.value().role == GroupRole::Slave)
    }

    /// Finds the coordinator IP for a stream.
    pub fn find_coordinator_ip_for_stream(&self, stream_id: &str) -> Option<String> {
        self.sessions
            .iter()
            .find(|r| r.key().stream_id == stream_id && r.value().role == GroupRole::Coordinator)
            .map(|r| r.key().speaker_ip.clone())
    }

    /// Gets all sessions across all streams.
    pub fn all_sessions(&self) -> Vec<PlaybackSession> {
        self.sessions.iter().map(|r| r.value().clone()).collect()
    }

    /// Finds a session for a speaker on a different stream than the given one.
    pub fn find_other_stream(
        &self,
        speaker_ip: &str,
        not_stream_id: &str,
    ) -> Option<(PlaybackSessionKey, PlaybackSession)> {
        // Use ip_index for O(1) lookup, then check if it's a different stream
        let key = self.ip_index.get(speaker_ip)?;
        if key.value().stream_id != not_stream_id {
            let session = self.sessions.get(key.value())?.value().clone();
            Some((key.value().clone(), session))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ─────────────────────────────────────────────────────────────────────────
    // GroupRole Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn group_role_default_is_coordinator() {
        assert_eq!(GroupRole::default(), GroupRole::Coordinator);
    }

    #[test]
    fn group_role_equality() {
        assert_eq!(GroupRole::Coordinator, GroupRole::Coordinator);
        assert_eq!(GroupRole::Slave, GroupRole::Slave);
        assert_ne!(GroupRole::Coordinator, GroupRole::Slave);
    }

    #[test]
    fn group_role_serializes_to_snake_case() {
        assert_eq!(
            serde_json::to_string(&GroupRole::Coordinator).unwrap(),
            "\"coordinator\""
        );
        assert_eq!(
            serde_json::to_string(&GroupRole::Slave).unwrap(),
            "\"slave\""
        );
    }

    // ─────────────────────────────────────────────────────────────────────────
    // PlaybackSessionKey Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn playback_session_key_equality() {
        let key1 = PlaybackSessionKey::new("stream1", "192.168.1.100");
        let key2 = PlaybackSessionKey::new("stream1", "192.168.1.100");
        let key3 = PlaybackSessionKey::new("stream1", "192.168.1.101");
        let key4 = PlaybackSessionKey::new("stream2", "192.168.1.100");

        assert_eq!(key1, key2);
        assert_ne!(key1, key3); // different speaker
        assert_ne!(key1, key4); // different stream
    }

    #[test]
    fn playback_session_key_hash_consistent() {
        use std::collections::HashMap;

        let mut map = HashMap::new();
        let key1 = PlaybackSessionKey::new("stream1", "192.168.1.100");
        map.insert(key1.clone(), "value1");

        let key2 = PlaybackSessionKey::new("stream1", "192.168.1.100");
        assert_eq!(map.get(&key2), Some(&"value1"));
    }

    // ─────────────────────────────────────────────────────────────────────────
    // PlaybackSession Tests
    // ─────────────────────────────────────────────────────────────────────────

    #[test]
    fn playback_session_coordinator_has_no_coordinator_ip() {
        let session = PlaybackSession {
            stream_id: "stream1".to_string(),
            speaker_ip: "192.168.1.100".to_string(),
            stream_url: "http://server:8080/stream/abc".to_string(),
            codec: AudioCodec::Aac,
            role: GroupRole::Coordinator,
            coordinator_ip: None,
            coordinator_uuid: Some("RINCON_XXX".to_string()),
            old_group: None,
        };

        assert_eq!(session.role, GroupRole::Coordinator);
        assert!(session.coordinator_ip.is_none());
        assert!(session.old_group.is_none());
    }

    #[test]
    fn playback_session_slave_has_coordinator_info() {
        let session = PlaybackSession {
            stream_id: "stream1".to_string(),
            speaker_ip: "192.168.1.101".to_string(),
            stream_url: "x-rincon:RINCON_XXX".to_string(),
            codec: AudioCodec::Aac,
            role: GroupRole::Slave,
            coordinator_ip: Some("192.168.1.100".to_string()),
            coordinator_uuid: Some("RINCON_XXX".to_string()),
            old_group: None,
        };

        assert_eq!(session.role, GroupRole::Slave);
        assert_eq!(session.coordinator_ip, Some("192.168.1.100".to_string()));
        assert!(session.stream_url.starts_with("x-rincon:"));
    }

    fn old_group(coordinator: &str) -> Option<OldGroup> {
        Some(OldGroup {
            coordinator_uuid: coordinator.to_string(),
            partners: vec![coordinator.to_string()],
            kept: false,
        })
    }

    #[test]
    fn playback_session_stores_the_group_it_left() {
        let session = PlaybackSession {
            stream_id: "stream1".to_string(),
            speaker_ip: "192.168.1.101".to_string(),
            stream_url: "x-rincon:RINCON_STREAMING".to_string(),
            codec: AudioCodec::Aac,
            role: GroupRole::Slave,
            coordinator_ip: Some("192.168.1.100".to_string()),
            coordinator_uuid: Some("RINCON_STREAMING".to_string()),
            old_group: old_group("RINCON_ORIGINAL"),
        };

        assert_eq!(session.old_group, old_group("RINCON_ORIGINAL"));
    }

    #[test]
    fn playback_session_serializes_correctly() {
        let session = PlaybackSession {
            stream_id: "stream1".to_string(),
            speaker_ip: "192.168.1.100".to_string(),
            stream_url: "http://server:8080/stream".to_string(),
            codec: AudioCodec::Aac,
            role: GroupRole::Coordinator,
            coordinator_ip: None,
            coordinator_uuid: Some("RINCON_XXX".to_string()),
            old_group: None,
        };

        let json = serde_json::to_value(&session).unwrap();
        assert_eq!(json["role"], "coordinator");
        assert_eq!(json["streamId"], "stream1");
        assert_eq!(json["speakerIp"], "192.168.1.100");
        assert!(json.get("coordinatorIp").is_none());
        assert!(json.get("originalCoordinatorUuid").is_none());
    }

    #[test]
    fn playback_session_slave_serializes_with_coordinator_ip() {
        let session = PlaybackSession {
            stream_id: "stream1".to_string(),
            speaker_ip: "192.168.1.101".to_string(),
            stream_url: "x-rincon:RINCON_XXX".to_string(),
            codec: AudioCodec::Aac,
            role: GroupRole::Slave,
            coordinator_ip: Some("192.168.1.100".to_string()),
            coordinator_uuid: Some("RINCON_XXX".to_string()),
            old_group: old_group("RINCON_ORIGINAL"),
        };

        let json = serde_json::to_value(&session).unwrap();
        assert_eq!(json["role"], "slave");
        assert_eq!(json["coordinatorIp"], "192.168.1.100");
        // The group it left stays in memory: it is never sent.
        assert!(json.get("oldGroup").is_none(), "{json}");
        assert!(json.get("originalCoordinatorUuid").is_none(), "{json}");
    }

    // ─────────────────────────────────────────────────────────────────────────
    // PlaybackSessionStore Tests
    // ─────────────────────────────────────────────────────────────────────────

    fn make_session(stream_id: &str, speaker_ip: &str, role: GroupRole) -> PlaybackSession {
        PlaybackSession {
            stream_id: stream_id.to_string(),
            speaker_ip: speaker_ip.to_string(),
            stream_url: match role {
                GroupRole::Coordinator => "http://server/stream".to_string(),
                GroupRole::Slave => "x-rincon:RINCON_100".to_string(),
            },
            codec: AudioCodec::Aac,
            role,
            coordinator_ip: match role {
                GroupRole::Coordinator => None,
                GroupRole::Slave => Some("192.168.1.100".to_string()),
            },
            coordinator_uuid: Some("RINCON_100".to_string()),
            old_group: None,
        }
    }

    #[test]
    fn insert_and_get_by_key() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));

        let session = store.get("s1", "192.168.1.100").unwrap();
        assert_eq!(session.stream_id, "s1");
        assert_eq!(session.speaker_ip, "192.168.1.100");
    }

    #[test]
    fn get_by_speaker_ip_uses_index() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));

        let session = store.get_by_speaker_ip("192.168.1.100").unwrap();
        assert_eq!(session.stream_id, "s1");
    }

    #[test]
    fn get_by_speaker_ip_returns_none_for_unknown() {
        let store = PlaybackSessionStore::new();
        assert!(store.get_by_speaker_ip("192.168.1.200").is_none());
    }

    #[test]
    fn remove_clears_index() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));

        let removed = store.remove("s1", "192.168.1.100");
        assert!(removed.is_some());
        assert!(store.get_by_speaker_ip("192.168.1.100").is_none());
        assert!(store.get("s1", "192.168.1.100").is_none());
    }

    #[test]
    fn insert_displacement_returns_old_session() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));

        let old = store.insert(make_session("s1", "192.168.1.100", GroupRole::Slave));
        assert!(old.is_some());
        assert_eq!(old.unwrap().role, GroupRole::Coordinator);

        // New session should be retrievable
        let session = store.get("s1", "192.168.1.100").unwrap();
        assert_eq!(session.role, GroupRole::Slave);
    }

    #[test]
    fn remove_all_for_stream() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));
        store.insert(make_session("s1", "192.168.1.101", GroupRole::Slave));
        store.insert(make_session("s2", "192.168.1.102", GroupRole::Coordinator));

        let removed = store.remove_all_for_stream("s1");
        assert_eq!(removed.len(), 2);

        // s1 sessions gone
        assert!(store.get_by_speaker_ip("192.168.1.100").is_none());
        assert!(store.get_by_speaker_ip("192.168.1.101").is_none());

        // s2 session still exists
        assert!(store.get_by_speaker_ip("192.168.1.102").is_some());
    }

    #[test]
    fn has_sessions_for_stream() {
        let store = PlaybackSessionStore::new();
        assert!(!store.has_sessions_for_stream("s1"));

        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));
        assert!(store.has_sessions_for_stream("s1"));
        assert!(!store.has_sessions_for_stream("s2"));
    }

    #[test]
    fn sync_detection_returns_none_for_unknown_speaker() {
        let store = PlaybackSessionStore::new();
        assert_eq!(store.is_in_sync_session("192.168.1.100"), None);
    }

    #[test]
    fn sync_detection_returns_false_for_solo_coordinator() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));
        assert_eq!(store.is_in_sync_session("192.168.1.100"), Some(false));
    }

    #[test]
    fn sync_detection_returns_true_when_slaves_exist() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));
        store.insert(make_session("s1", "192.168.1.101", GroupRole::Slave));

        assert_eq!(store.is_in_sync_session("192.168.1.100"), Some(true));
        assert_eq!(store.is_in_sync_session("192.168.1.101"), Some(true));
    }

    #[test]
    fn find_other_stream() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));

        // Same stream - should return None
        assert!(store.find_other_stream("192.168.1.100", "s1").is_none());

        // Different stream - should find it
        let result = store.find_other_stream("192.168.1.100", "s2");
        assert!(result.is_some());
        let (key, session) = result.unwrap();
        assert_eq!(key.stream_id, "s1");
        assert_eq!(session.speaker_ip, "192.168.1.100");
    }

    #[test]
    fn get_slaves_for_coordinator() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));
        store.insert(make_session("s1", "192.168.1.101", GroupRole::Slave));
        store.insert(make_session("s1", "192.168.1.102", GroupRole::Slave));

        let slaves = store.get_slaves_for_coordinator("s1", "192.168.1.100");
        assert_eq!(slaves.len(), 2);
    }

    #[test]
    fn has_slaves_for_stream() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));
        assert!(!store.has_slaves_for_stream("s1"));

        store.insert(make_session("s1", "192.168.1.101", GroupRole::Slave));
        assert!(store.has_slaves_for_stream("s1"));
    }

    #[test]
    fn find_coordinator_ip_for_stream() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));
        store.insert(make_session("s1", "192.168.1.101", GroupRole::Slave));

        assert_eq!(
            store.find_coordinator_ip_for_stream("s1"),
            Some("192.168.1.100".to_string())
        );
        assert_eq!(store.find_coordinator_ip_for_stream("s2"), None);
    }

    #[test]
    fn all_sessions_returns_everything() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));
        store.insert(make_session("s2", "192.168.1.101", GroupRole::Coordinator));

        assert_eq!(store.all_sessions().len(), 2);
    }

    #[test]
    fn sessions_for_stream_leaves_other_streams_out() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));
        store.insert(make_session("s1", "192.168.1.101", GroupRole::Slave));
        store.insert(make_session("s2", "192.168.1.102", GroupRole::Coordinator));

        let mut ips: Vec<String> = store
            .sessions_for_stream("s1")
            .into_iter()
            .map(|session| session.speaker_ip)
            .collect();
        ips.sort();
        assert_eq!(ips, ["192.168.1.100", "192.168.1.101"]);
        assert!(store.sessions_for_stream("s3").is_empty());
    }

    #[test]
    fn get_ips_for_stream() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));
        store.insert(make_session("s1", "192.168.1.101", GroupRole::Slave));
        store.insert(make_session("s2", "192.168.1.102", GroupRole::Coordinator));

        let mut ips = store.get_ips_for_stream("s1");
        ips.sort();
        assert_eq!(ips, vec!["192.168.1.100", "192.168.1.101"]);
    }

    /// Both roles count: a slave never fetches the URL itself, but a promotion
    /// hands it the stream while its session still reads `Slave`.
    #[test]
    fn allowed_reader_ips_covers_every_role_and_only_this_stream() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));
        store.insert(make_session("s1", "192.168.1.101", GroupRole::Slave));
        store.insert(make_session("s2", "192.168.1.102", GroupRole::Coordinator));

        let mut ips = store.allowed_reader_ips("s1");
        ips.sort();
        assert_eq!(ips, vec!["192.168.1.100", "192.168.1.101"]);
    }

    /// The window this closes: `start_single` calls `play_uri` and only
    /// inserts the session afterwards, but the speaker fetches the moment it
    /// receives `Play`. The start guard must admit it for that whole stretch.
    #[tokio::test]
    async fn a_speaker_mid_start_is_allowed_before_its_session_exists() {
        let store = PlaybackSessionStore::new();
        assert!(store.allowed_reader_ips("s1").is_empty());

        let start = store.lock_speaker_start("s1", "192.168.1.100").await;
        assert_eq!(store.allowed_reader_ips("s1"), vec!["192.168.1.100"]);
        // Only for the stream being started.
        assert!(store.allowed_reader_ips("s2").is_empty());

        // A start that fails leaves nothing behind.
        drop(start);
        assert!(store.allowed_reader_ips("s1").is_empty());
    }

    /// A successful start hands off from the admission to the session, so the
    /// speaker is allowed continuously across the guard's release.
    #[tokio::test]
    async fn admission_hands_over_to_the_session_it_created() {
        let store = PlaybackSessionStore::new();
        let start = store.lock_speaker_start("s1", "192.168.1.100").await;
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));

        assert_eq!(store.allowed_reader_ips("s1"), vec!["192.168.1.100"]);
        drop(start);
        assert_eq!(store.allowed_reader_ips("s1"), vec!["192.168.1.100"]);
    }

    #[test]
    fn ip_index_updated_on_stream_switch() {
        let store = PlaybackSessionStore::new();
        // Speaker plays stream s1
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));
        assert_eq!(
            store.get_by_speaker_ip("192.168.1.100").unwrap().stream_id,
            "s1"
        );

        // Speaker switches to stream s2 - insert new session for same IP
        store.insert(make_session("s2", "192.168.1.100", GroupRole::Coordinator));
        // ip_index should point to the latest session
        assert_eq!(
            store.get_by_speaker_ip("192.168.1.100").unwrap().stream_id,
            "s2"
        );

        // The displaced session is gone, not left as a phantom reachable only
        // by composite key.
        assert!(store.get("s1", "192.168.1.100").is_none());
        assert_eq!(store.all_sessions().len(), 1);
    }

    #[test]
    fn insert_displacing_another_stream_leaves_no_orphan() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));
        store.insert(make_session("s1", "192.168.1.101", GroupRole::Slave));

        // A second client takes .100 for its own stream without stopping s1 first.
        store.insert(make_session("s2", "192.168.1.100", GroupRole::Coordinator));

        // Exactly one session for that speaker, and it is the new one.
        let for_speaker: Vec<_> = store
            .all_sessions()
            .into_iter()
            .filter(|s| s.speaker_ip == "192.168.1.100")
            .collect();
        assert_eq!(for_speaker.len(), 1);
        assert_eq!(for_speaker[0].stream_id, "s2");
        assert_eq!(
            store
                .get_key_by_speaker_ip("192.168.1.100")
                .unwrap()
                .stream_id,
            "s2"
        );

        // s1 keeps its other speaker; only the contended one moved.
        assert_eq!(store.get_ips_for_stream("s1"), vec!["192.168.1.101"]);
    }

    #[test]
    fn insert_same_key_does_not_evict_itself() {
        let store = PlaybackSessionStore::new();
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Coordinator));

        // Role change on the same (stream, speaker) pair must survive.
        store.insert(make_session("s1", "192.168.1.100", GroupRole::Slave));

        let session = store.get_by_speaker_ip("192.168.1.100").unwrap();
        assert_eq!(session.role, GroupRole::Slave);
        assert_eq!(store.all_sessions().len(), 1);
    }

    /// A PCM coordinator session on `stream_id` as the companion records it:
    /// the stream's base URL, which every segment matches by stream id.
    fn pcm_session(stream_id: &str, speaker_ip: &str) -> PlaybackSession {
        PlaybackSession {
            stream_url: format!("http://192.168.1.2:49400/stream/{stream_id}/live"),
            codec: AudioCodec::Pcm,
            ..make_session(stream_id, speaker_ip, GroupRole::Coordinator)
        }
    }

    #[test]
    fn a_superseded_stream_is_recognised_by_stream_id_on_that_speaker_only() {
        let store = PlaybackSessionStore::new();
        store.supersede(&pcm_session("old", "192.168.1.100"));

        for segment in ["live.wav", "live/1.wav"] {
            let uri = format!("http://192.168.1.2:49400/stream/old/{segment}");
            assert!(store.is_superseded_echo("192.168.1.100", &uri), "{uri}");
            assert!(!store.is_superseded_echo("192.168.1.101", &uri), "{uri}");
        }
        for other in [
            "http://192.168.1.2:49400/stream/new/live.wav",
            "http://192.168.1.9:49400/stream/old/live.wav",
            "x-rincon-queue:RINCON_100#0",
        ] {
            assert!(!store.is_superseded_echo("192.168.1.100", other), "{other}");
        }
    }

    #[test]
    fn removing_the_speakers_session_or_clearing_forgets_the_superseded_stream() {
        let old_uri = "http://192.168.1.2:49400/stream/old/live.wav";
        let store = PlaybackSessionStore::new();

        store.supersede(&pcm_session("old", "192.168.1.100"));
        store.insert(pcm_session("new", "192.168.1.100"));
        assert!(store.is_superseded_echo("192.168.1.100", old_uri));
        store.remove("new", "192.168.1.100");
        assert!(!store.is_superseded_echo("192.168.1.100", old_uri));

        store.supersede(&pcm_session("old", "192.168.1.100"));
        store.insert(pcm_session("new", "192.168.1.100"));
        store.remove_all_for_stream("new");
        assert!(!store.is_superseded_echo("192.168.1.100", old_uri));

        store.supersede(&pcm_session("old", "192.168.1.100"));
        store.clear_superseded("192.168.1.100");
        assert!(!store.is_superseded_echo("192.168.1.100", old_uri));
    }
}

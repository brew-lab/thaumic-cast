//! Casts on a fake speaker's local Control API: playback sessions, cloud
//! queue loads and the playback a group reports, as recorded from firmware
//! 86.10.
//!
//! * `playbackSession:1 createSession` on a group the speaker leads creates
//!   a session, evicting any other there (reason `Replaced`, as another app's
//!   session does). `joinSession` returns the session of the same app id if
//!   there is one (`sessionCreated: false`), or creates one.
//! * `loadCloudQueue` reads the queue as a speaker does, from the speaker's
//!   own address: `context`, then `itemWindow?reason=load&itemId=…`. It plays
//!   the item named, fetching its `mediaUrl` the way `Play` fetches a URI, and
//!   answers once that fetch has its response headers.
//! * When the item's body ends on its own the speaker moves on to the item
//!   listed after it, staying PLAYING, and fetches it; with none listed it
//!   asks the queue again (`reason=queueCompleted`), and with still none the
//!   group is PAUSED at the item's declared length. A next item it cannot
//!   fetch gets a `playbackError` and leaves the group PAUSED on that item.
//! * `loadStreamUrl` plays a stream URL, fetched as `loadCloudQueue`'s item
//!   is, under an item id the speaker makes up.
//!   While it is paused, which reads as IDLE, it names no item at all, not
//!   even on a room the paused group is handed to (Play:1, 2026-12-23).
//! * `playback:1 getPlaybackStatus` reports the state, the item and the item
//!   before it; the position is a fixed 5 s while playing, as RelTime is.
//!   `pause` pauses; with nothing loaded it is refused
//!   (`ERROR_PLAYBACK_NO_CONTENT`).
//! * `leaveSession` ends the session: its subscribers get
//!   `ERROR_SESSION_EVICTED` with reason `AV Transport URI changed`, the same
//!   reason as any other eviction, and the group goes idle.
//! * `subscribe` to `playback:1` pushes the group's status at once and on
//!   every change; to `playbackSession:1`, its session's errors.
//! * The Sonos app can take a group over ([`FakeSonosSystem::take_over_on_lan`]).
//! * `groups:1 modifyGroupMembers` on a group's coordinator adds and removes
//!   players, on the same model as the UPnP joins and leaves: an added room
//!   plays what the group plays, a refused one ([`FakeSonosSystem::refuse_join`])
//!   is answered as accepted and never changes, so only a read-back can tell.
//!   A follower can take itself out, whether or not its coordinator answers.
//!   A coordinator that leaves promotes the first room left, which takes the
//!   group's session and stays PAUSED, and the old coordinator's subscribers
//!   get `groupCoordinatorChanged` (`GROUP_STATUS_MOVED`) naming it.
//! * A room asked about a group that another one leads, or about a session
//!   there, answers the same `GROUP_STATUS_MOVED`, with that one's address. This
//!   has been recorded from a follower and from the coordinator that left, and
//!   is assumed of any other room. What `groupVolume:1` and `groups:1` answer
//!   has not been recorded: the fake refuses them.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::sonos::lan::protocol::Frame;
use crate::sonos::types::TransportState;

use super::lan::{
    event_as, group_id, group_json, leads, not_here, refusal, reply, websocket_url, LanSession,
    Subscriber,
};
use super::{FakeSonosSystem, FakeSpeaker};

/// The playback namespace.
pub(super) const PLAYBACK: &str = "playback:1";
/// The session namespace.
pub(super) const SESSION: &str = "playbackSession:1";

/// One queue request a speaker made.
#[derive(Debug, Clone)]
pub(crate) struct QueueRead {
    /// The speaker that made it.
    pub speaker_ip: String,
    /// The URL asked for.
    pub url: String,
    /// The HTTP status answered, or 0 if none.
    pub status: u16,
}

/// Answers a cast command, or replies itself and returns `None`.
pub(super) async fn answer(
    system: &Arc<FakeSonosSystem>,
    speaker: &Arc<FakeSpeaker>,
    frame: &Frame,
    command: &str,
    target: &str,
    out: &mpsc::UnboundedSender<String>,
) -> Option<Result<Value, Value>> {
    let of_session = session_group(system, target);
    let group = of_session.as_deref().unwrap_or(target);
    if let Some(leader) = leader_by_held_view(system, speaker, group) {
        return Some(Err(moved_to(system, leader)));
    }
    let mut leaders = system.speakers.iter().filter(|s| leads(s));
    let leader = leaders.find(|s| group_id(s) == group);
    let on_my_group = leader.is_some_and(|leader| leader.uuid == speaker.uuid);
    if let Some(leader) = leader.filter(|_| !on_my_group) {
        return Some(Err(moved_to(system, leader)));
    }
    let result = match (frame.namespace(), command) {
        (PLAYBACK, _) if !on_my_group => Err(not_here(target)),
        (PLAYBACK, "getPlaybackStatus") => Ok(status(speaker)),
        (PLAYBACK, "subscribe") => {
            let _ = out.send(reply(frame, command, Ok(json!({}))));
            let _ = out.send(status_event(speaker));
            subscribe(system, speaker, PLAYBACK, target, out);
            return None;
        }
        (PLAYBACK, "pause") => {
            system.wait_while_dry(speaker).await;
            if speaker.state.lock().lan.item_id.is_none() {
                Err(
                    json!({ "_objectType": "playbackError", "errorCode": "ERROR_PLAYBACK_NO_CONTENT" }),
                )
            } else {
                speaker.pause();
                system.push_status(speaker);
                Ok(json!({}))
            }
        }
        (SESSION, "createSession" | "joinSession") if !on_my_group => Err(not_here(target)),
        (SESSION, "createSession") => {
            let app_id = frame.body["appId"].as_str().unwrap_or_default();
            Ok(open_session(system, speaker, target, app_id, false))
        }
        (SESSION, "joinSession") if system.lan.joins_refused.load(Ordering::SeqCst) => {
            Err(refusal("ERROR_SESSION_JOIN_FAILED", "refused by the test"))
        }
        (SESSION, "joinSession") => {
            let app_id = frame.body["appId"].as_str().unwrap_or_default();
            Ok(open_session(system, speaker, target, app_id, true))
        }
        (SESSION, _) if session_group(system, target).as_deref() != Some(&group_id(speaker)) => {
            Err(refusal(
                "ERROR_INVALID_OBJECT_ID",
                "There is no session on this player.",
            ))
        }
        (SESSION, "subscribe") => {
            let _ = out.send(reply(frame, command, Ok(json!({}))));
            subscribe(system, speaker, SESSION, target, out);
            return None;
        }
        (SESSION, "loadCloudQueue") => load(system, speaker, &frame.body).await,
        (SESSION, "loadStreamUrl") => load_stream(system, speaker, &frame.body).await,
        (SESSION, "refreshCloudQueue") => Ok(json!({})),
        (SESSION, "leaveSession") => {
            let group = group_id(speaker);
            let session = system.lan.sessions.lock().remove(&group);
            if let Some(session) = session {
                evict(system, speaker, &session, "AV Transport URI changed");
            }
            Ok(json!({}))
        }
        _ => Err(refusal(
            "ERROR_UNSUPPORTED_COMMAND",
            "Not modelled by the fake",
        )),
    };
    Some(result)
}

/// Whether a `modifyGroupMembers` body only takes `speaker` itself out of its
/// group: the one change measured to work when sent to a follower.
pub(super) fn only_leaves(speaker: &FakeSpeaker, body: &Value) -> bool {
    body["playerIdsToAdd"] == json!([]) && body["playerIdsToRemove"] == json!([speaker.uuid])
}

/// Applies a `modifyGroupMembers` body sent to `speaker`, and returns the
/// `groupInfo` of the group it is then in.
pub(super) fn modify_members(
    system: &FakeSonosSystem,
    speaker: &Arc<FakeSpeaker>,
    body: &Value,
) -> Value {
    let ids = |key: &str| -> Vec<String> {
        body[key]
            .as_array()
            .map(|ids| {
                ids.iter()
                    .filter_map(|id| id.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    };
    for id in ids("playerIdsToAdd") {
        let Some(member) = system.speakers.iter().find(|s| s.uuid == id) else {
            continue;
        };
        let refused = (member.ip_string(), speaker.uuid.clone());
        if system.refused_joins.lock().contains(&refused) {
            continue;
        }
        system.record_join(member, &speaker.uuid);
        system.knows_of_its_move(member);
        member.abort_fetch();
        let mut state = member.state.lock();
        state.transport = speaker.transport_state();
        state.coordinator_uuid = speaker.uuid.clone();
        state.current_uri = format!("x-rincon:{}", speaker.uuid);
        state.next_uri.clear();
    }
    for id in ids("playerIdsToRemove") {
        let Some(member) = system.speakers.iter().find(|s| s.uuid == id) else {
            continue;
        };
        system.take_out(member);
        system.knows_of_its_move(member);
    }
    let leads = system
        .zone_groups()
        .into_iter()
        .find(|(_, members)| members.iter().any(|m| m.uuid == speaker.uuid));
    let group = leads.map_or(Value::Null, |(coordinator, members)| {
        group_json(&coordinator, &members)
    });
    system.push_groups();
    json!({ "_objectType": "groupInfo", "group": group })
}

/// The other room that `speaker`, still reporting the groups as they were (see
/// [`FakeSonosSystem::hold_lan_groups_on`]), takes for the leader of `group`.
fn leader_by_held_view<'a>(
    system: &'a FakeSonosSystem,
    speaker: &FakeSpeaker,
    group: &str,
) -> Option<&'a Arc<FakeSpeaker>> {
    let held = system.lan.held_groups.lock();
    let listed = held.get(&speaker.uuid)?["groups"].as_array()?;
    let led_by = &listed.iter().find(|g| g["id"] == group)?["coordinatorId"];
    let leader = system.speakers.iter().find(|s| *led_by == s.uuid);
    leader.filter(|s| s.uuid != speaker.uuid)
}

/// What a call for a group that `promoted` leads now is answered by any other
/// room.
pub(super) fn moved_to(system: &FakeSonosSystem, promoted: &FakeSpeaker) -> Value {
    json!({
        "_objectType": "groupCoordinatorChanged",
        "groupStatus": "GROUP_STATUS_MOVED",
        "groupName": promoted.name,
        "websocketUrl": websocket_url(system, promoted),
        "playerId": promoted.uuid,
    })
}

/// The coordinator `speaker` leaves its group: the first room left is
/// promoted and takes the group's session, in `left_in`; `speaker`'s
/// subscribers are told where the group went.
pub(super) fn coordinator_leaves(
    system: &FakeSonosSystem,
    speaker: &FakeSpeaker,
    left_in: TransportState,
) {
    let old_group = group_id(speaker);
    let promoted = system.followers_of(speaker).first().cloned();
    let lan = speaker.state.lock().lan.clone();
    system.leave_group(speaker, None);
    {
        let mut state = speaker.state.lock();
        let played = state.lan.item_id.take();
        state.lan.previous_item_id = played.or(state.lan.previous_item_id.take());
        state.lan.next = None;
    }
    let Some(promoted) = promoted else {
        return;
    };
    // The session is the group's, whose id the promoted room has now.
    if system.lan.sessions.lock().contains_key(&old_group) {
        let mut state = promoted.state.lock();
        let radio = lan.item_id.as_deref();
        let radio = radio.is_some_and(|id| id.starts_with("stream-"));
        state.lan = lan;
        state.transport = match left_in {
            TransportState::Paused if radio => TransportState::Stopped,
            left_in => left_in,
        };
    }
    if !system.lan.moves_untold.load(Ordering::SeqCst) {
        let moved = moved_to(system, &promoted);
        let kind = "groupCoordinatorChanged";
        let text = event_as("global", kind, "groupId", &old_group, moved);
        system.push_lan_text(Some(speaker), PLAYBACK, &old_group, &text);
    }
    system.push_status(&promoted);
}

impl FakeSonosSystem {
    /// Takes the coordinator in room `name` out of its group in the Sonos
    /// app, as the household would: a cast's session moves with the group to
    /// the room promoted in its place.
    pub fn coordinator_leaves_in_app(&self, name: &str) {
        coordinator_leaves(self, self.speaker_named(name), TransportState::Paused);
        if !self.lan.moves_untold.load(Ordering::SeqCst) {
            self.push_groups();
        }
    }

    /// Refuses every `joinSession` from now on.
    pub fn refuse_session_joins(&self) {
        self.lan.joins_refused.store(true, Ordering::SeqCst);
    }

    /// The casts' audio has stopped coming: from now on a speaker answers no
    /// `pause` (port 1443) or `Stop` (UPnP) while its stream's connection is
    /// open, as hardware waiting for more does for about 10 s.
    pub fn run_dry(&self) {
        self.lan.dry.store(true, Ordering::SeqCst);
    }

    /// Holds a command back as [`Self::run_dry`] says.
    pub(super) async fn wait_while_dry(&self, speaker: &FakeSpeaker) {
        while self.lan.dry.load(Ordering::SeqCst) && speaker.is_fetching() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Has no subscriber told from now on that a coordinator left, nor where
    /// its group went, as when the pushes are lost: a call for the group is
    /// answered with that, as hardware does.
    pub fn lose_group_moves(&self) {
        self.lan.moves_untold.store(true, Ordering::SeqCst);
    }

    /// [`Self::coordinator_leaves_in_app`], with the promoted room stopped, as
    /// the group was: it had run out of audio.
    pub fn coordinator_leaves_starved_in_app(&self, name: &str) {
        coordinator_leaves(self, self.speaker_named(name), TransportState::Stopped);
    }

    /// [`Self::coordinator_leaves_in_app`], with the promoted room playing on
    /// by itself: on hardware one asked for the stream from the byte its
    /// leader had got to (2026-12-22).
    pub fn coordinator_leaves_playing_in_app(&self, name: &str) {
        coordinator_leaves(self, self.speaker_named(name), TransportState::Playing);
        self.push_groups();
    }
}

fn subscribe(
    system: &FakeSonosSystem,
    speaker: &FakeSpeaker,
    namespace: &str,
    target: &str,
    out: &mpsc::UnboundedSender<String>,
) {
    system.lan.subscribers.lock().push(Subscriber {
        speaker_ip: speaker.ip.to_string(),
        namespace: namespace.to_string(),
        target: target.to_string(),
        out: out.clone(),
    });
}

/// The group a session is on.
fn session_group(system: &FakeSonosSystem, session_id: &str) -> Option<String> {
    system
        .lan
        .sessions
        .lock()
        .iter()
        .find(|(_, s)| s.id == session_id)
        .map(|(group, _)| group.clone())
}

/// Creates a session on `group`, or with `join`, returns the one of the same
/// app there.
fn open_session(
    system: &FakeSonosSystem,
    speaker: &FakeSpeaker,
    group: &str,
    app_id: &str,
    join: bool,
) -> Value {
    let existing = system.lan.sessions.lock().get(group).cloned();
    if let Some(session) = &existing {
        if join && session.app_id == app_id {
            return json!({ "_objectType": "sessionStatus", "sessionId": session.id,
                           "sessionState": "SESSION_STATE_CONNECTED", "sessionCreated": false });
        }
        evict(system, speaker, session, "Replaced");
    }
    let n = system.lan.next_session.fetch_add(1, Ordering::Relaxed);
    let session = LanSession {
        id: format!("{group}@{n}"),
        app_id: app_id.to_string(),
    };
    system
        .lan
        .sessions
        .lock()
        .insert(group.to_string(), session.clone());
    json!({ "_objectType": "sessionStatus", "sessionId": session.id,
            "sessionState": "SESSION_STATE_CONNECTED", "sessionCreated": true })
}

/// Tells `session`'s subscribers it was evicted for `reason`, and leaves the
/// group idle.
fn evict(system: &FakeSonosSystem, speaker: &FakeSpeaker, session: &LanSession, reason: &str) {
    let text = event_as(
        "playbackSession",
        "sessionError",
        "sessionId",
        &session.id,
        json!({ "_objectType": "sessionError", "errorCode": "ERROR_SESSION_EVICTED", "reason": reason }),
    );
    // Which sockets hear of it has not been recorded: here, all of them.
    system.push_lan_text(None, SESSION, &session.id, &text);
    speaker.abort_fetch();
    {
        let mut state = speaker.state.lock();
        state.transport = TransportState::Stopped;
        state.current_uri.clear();
        let played = state.lan.item_id.take();
        state.lan.previous_item_id = played.or(state.lan.previous_item_id.take());
        state.lan.position_ms = 0;
    }
    system.push_status(speaker);
}

/// Loads the item named in a `loadCloudQueue` body, reading the queue first
/// as a speaker does.
async fn load(
    system: &Arc<FakeSonosSystem>,
    speaker: &Arc<FakeSpeaker>,
    body: &Value,
) -> Result<Value, Value> {
    let base = body["queueBaseUrl"].as_str().unwrap_or_default();
    let item_id = body["itemId"].as_str().unwrap_or_default();
    let failed = || {
        Err(
            json!({ "_objectType": "playbackError", "errorCode": "ERROR_PLAYBACK_FAILED",
                    "reason": "ERROR_CANT_REACH_SERVER" }),
        )
    };
    if read_queue(system, speaker, &format!("{base}context"))
        .await
        .is_none()
    {
        return failed();
    }
    let window = format!("{base}itemWindow?reason=load&itemId={item_id}");
    let Some(window) = read_queue(system, speaker, &window).await else {
        return failed();
    };
    let Some(item) = window["items"]
        .as_array()
        .and_then(|items| items.iter().find(|i| i["id"] == item_id))
    else {
        return failed();
    };
    let media_url = item["track"]["mediaUrl"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let next = next_after(&window, item_id);
    {
        let mut state = speaker.state.lock();
        state.lan.queue_base = base.to_string();
        state.lan.next = next;
        let played = state.lan.item_id.replace(item_id.to_string());
        if played.as_deref() != Some(item_id) {
            state.lan.previous_item_id = played.or(state.lan.previous_item_id.take());
        }
        state.lan.duration_ms = item["track"]["durationMillis"].as_u64();
        state.lan.position_ms = 5_000;
        state.current_uri = media_url.clone();
        state.next_uri.clear();
        state.transport = TransportState::Playing;
    }
    speaker.start_fetch(system, media_url).await;
    system.push_status(speaker);
    Ok(json!({}))
}

/// The item an `itemWindow` answer lists after `item_id`.
fn next_after(window: &Value, item_id: &str) -> Option<(String, String, Option<u64>)> {
    let items = window["items"].as_array()?;
    let at = items.iter().position(|i| i["id"] == item_id)?;
    let next = items.get(at + 1)?;
    Some((
        next["id"].as_str()?.to_string(),
        next["track"]["mediaUrl"].as_str()?.to_string(),
        next["track"]["durationMillis"].as_u64(),
    ))
}

/// Plays the stream URL in a `loadStreamUrl` body, fetching it from the
/// speaker's own address. The speaker names the item itself.
async fn load_stream(
    system: &Arc<FakeSonosSystem>,
    speaker: &Arc<FakeSpeaker>,
    body: &Value,
) -> Result<Value, Value> {
    let url = body["streamUrl"].as_str().unwrap_or_default().to_string();
    let n = system.lan.next_session.fetch_add(1, Ordering::Relaxed);
    {
        let mut state = speaker.state.lock();
        let played = state.lan.item_id.replace(format!("stream-{n}"));
        state.lan.previous_item_id = played.or(state.lan.previous_item_id.take());
        state.lan.duration_ms = None;
        state.lan.position_ms = 5_000;
        state.lan.next = None;
        state.current_uri = url.clone();
        state.next_uri.clear();
        state.transport = TransportState::Playing;
    }
    speaker.start_fetch(system, url).await;
    system.push_status(speaker);
    Ok(json!({}))
}

/// GETs a queue URL from the speaker's own address and records it; the JSON
/// of a 200.
async fn read_queue(system: &FakeSonosSystem, speaker: &FakeSpeaker, url: &str) -> Option<Value> {
    let response = speaker.fetcher.get(url).send().await;
    let status = response.as_ref().map_or(0, |r| r.status().as_u16());
    system.queue_reads.lock().push(QueueRead {
        speaker_ip: speaker.ip.to_string(),
        url: url.to_string(),
        status,
    });
    let response = response.ok().filter(|r| r.status().is_success())?;
    response.json().await.ok()
}

/// The status `getPlaybackStatus` reports for the group `speaker` leads.
fn status(speaker: &FakeSpeaker) -> Value {
    let state = speaker.state.lock();
    let playback_state = match state.transport {
        TransportState::Playing => "PLAYBACK_STATE_PLAYING",
        TransportState::Paused => "PLAYBACK_STATE_PAUSED",
        TransportState::Transitioning => "PLAYBACK_STATE_BUFFERING",
        TransportState::Stopped => "PLAYBACK_STATE_IDLE",
    };
    let item = state.lan.item_id.clone().filter(|id| {
        let radio = id.starts_with("stream-");
        !(radio && state.transport == TransportState::Stopped)
    });
    json!({
        "_objectType": "playbackStatus",
        "playbackState": playback_state,
        "positionMillis": state.lan.position_ms,
        "itemId": item.unwrap_or_default(),
        "previousItemId": state.lan.previous_item_id.clone().unwrap_or_default(),
    })
}

fn status_event(speaker: &FakeSpeaker) -> String {
    event_as(
        PLAYBACK,
        "playbackStatus",
        "groupId",
        &group_id(speaker),
        status(speaker),
    )
}

impl FakeSonosSystem {
    /// Pushes the status of the group `speaker` leads to its subscribers.
    pub(super) fn push_status(&self, speaker: &FakeSpeaker) {
        let status = status_event(speaker);
        self.push_lan_text(Some(speaker), PLAYBACK, &group_id(speaker), &status);
    }

    /// A loaded item's body ended on its own: the speaker moves on to the
    /// item listed after it, asking the queue again if none is, and returns
    /// its media URL; or, with none, the group pauses at the item's declared
    /// length.
    pub(super) async fn lan_advance(&self, speaker: &FakeSpeaker) -> Option<String> {
        let (current, base, next) = {
            let state = speaker.state.lock();
            if state.transport != TransportState::Playing {
                return None;
            }
            let current = state.lan.item_id.clone()?;
            (
                current,
                state.lan.queue_base.clone(),
                state.lan.next.clone(),
            )
        };
        let next = match next {
            Some(next) => Some(next),
            None => {
                let url = format!("{base}itemWindow?reason=queueCompleted&itemId={current}");
                read_queue(self, speaker, &url)
                    .await
                    .and_then(|window| next_after(&window, &current))
            }
        };
        let Some((id, url, duration_ms)) = next else {
            self.lan_item_ended(speaker);
            return None;
        };
        {
            let mut state = speaker.state.lock();
            state.lan.previous_item_id = Some(current);
            state.lan.item_id = Some(id);
            state.lan.duration_ms = duration_ms;
            state.lan.position_ms = 5_000;
            state.lan.next = None;
            state.current_uri = url.clone();
        }
        self.push_status(speaker);
        Some(url)
    }

    /// The item moved on to could not be fetched: a `playbackError`, and the
    /// group PAUSED on it, as hardware does.
    pub(super) fn lan_item_failed(&self, speaker: &FakeSpeaker) {
        let item = {
            let mut state = speaker.state.lock();
            let Some(item) = state.lan.item_id.clone() else {
                return;
            };
            state.transport = TransportState::Paused;
            state.lan.position_ms = 0;
            item
        };
        let text = event_as(
            PLAYBACK,
            "playbackError",
            "groupId",
            &group_id(speaker),
            json!({ "_objectType": "playbackError", "errorCode": "ERROR_PLAYBACK_FAILED",
                    "reason": "ERROR_CANT_REACH_SERVER", "itemId": item }),
        );
        self.push_lan_text(Some(speaker), PLAYBACK, &group_id(speaker), &text);
        self.push_status(speaker);
    }

    /// A loaded item's body ended on its own with nothing after it: the
    /// group pauses at the item's declared length, as hardware does at the
    /// end of a queue.
    fn lan_item_ended(&self, speaker: &FakeSpeaker) {
        {
            let mut state = speaker.state.lock();
            if state.lan.item_id.is_none() || state.transport != TransportState::Playing {
                return;
            }
            state.transport = TransportState::Paused;
            state.lan.position_ms = state.lan.duration_ms.unwrap_or(state.lan.position_ms);
        }
        self.push_status(speaker);
    }

    /// Another app takes over the group the speaker in room `name` leads, as
    /// the Sonos app does: our session is evicted (`Replaced`) and its audio
    /// stops.
    pub fn take_over_on_lan(&self, name: &str) {
        let speaker = self.speaker_named(name);
        let session = self.lan.sessions.lock().remove(&group_id(speaker));
        if let Some(session) = session {
            evict(self, speaker, &session, "Replaced");
        }
    }

    /// Another app takes over the group the speaker in room `name` leads and
    /// plays there, and we are not told: the eviction is lost, as with a
    /// socket that is down.
    pub fn take_over_unseen(&self, name: &str) {
        let speaker = self.speaker_named(name);
        self.lan.sessions.lock().insert(
            group_id(speaker),
            LanSession {
                id: "another app's".into(),
                app_id: "com.example.other".into(),
            },
        );
        speaker.abort_fetch();
        let mut state = speaker.state.lock();
        state.lan.previous_item_id = state.lan.item_id.replace("another app's".into());
        state.transport = TransportState::Playing;
        state.current_uri.clear();
    }

    /// Pauses the group the speaker in room `name` leads in the Sonos app.
    pub fn pause_in_app(&self, name: &str) {
        let speaker = self.speaker_named(name);
        speaker.pause();
        self.push_status(speaker);
    }

    /// Cuts the companion off from every speaker (see [`Self::unplug`]), as a
    /// Wi-Fi drop on its side does, until each is plugged in again. The one in
    /// room `name`, playing a cast's queue, plays out what it holds and closes
    /// its fetch part way: it is left PAUSED on the next segment, which it
    /// could not fetch.
    pub fn cut_companion_off(&self, name: &str) {
        for speaker in self.speakers() {
            self.unplug(&speaker.name);
        }
        let speaker = self.speaker_named(name);
        speaker.abort_fetch();
        let mut state = speaker.state.lock();
        let (next, media_url, duration_ms) = state.lan.next.take().expect("a next segment");
        state.lan.previous_item_id = state.lan.item_id.replace(next);
        state.lan.duration_ms = duration_ms;
        state.lan.position_ms = 0;
        state.current_uri = media_url;
        state.transport = TransportState::Paused;
    }

    /// The playback session on the group the speaker in room `name` leads.
    pub fn lan_session(&self, name: &str) -> Option<String> {
        let group = group_id(self.speaker_named(name));
        self.lan.sessions.lock().get(&group).map(|s| s.id.clone())
    }

    /// Whatever the speaker in room `name` plays comes to its end, untold.
    pub fn go_idle(&self, name: &str) {
        self.speaker_named(name).state.lock().transport = TransportState::Stopped;
    }

    /// Drops every socket to the speaker in room `name` from its side.
    pub fn drop_lan_sockets(&self, name: &str) {
        let ip = self.speaker_named(name).ip.to_string();
        for (at, dropped) in self.lan.sockets.lock().iter() {
            if *at == ip {
                dropped.notify_one();
            }
        }
    }

    /// Every queue request the speakers made, in order.
    pub fn queue_reads(&self) -> Vec<QueueRead> {
        self.queue_reads.lock().clone()
    }
}

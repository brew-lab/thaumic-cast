//! Sonos topology monitoring service.
//!
//! Responsibilities:
//! - Background topology discovery loop
//! - IP change detection and re-subscription
//! - GENA subscription lifecycle management
//! - Manual refresh coordination
//! - Network health monitoring
//! - Household change reporting: each SOAP answer is compared with the one
//!   before it, and satellites dropping off, reboots, radio changes, vanished
//!   devices and membership changes are logged, sent to clients and added to
//!   the timeline of any speaker fetching one of our streams they concern

use std::collections::{BTreeSet, HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::future::join_all;
use futures::stream::{FuturesUnordered, StreamExt};
use parking_lot::{Mutex, RwLock};
use reqwest::Client;
use tokio::sync::{mpsc, Notify};
use tokio_util::sync::CancellationToken;

use crate::context::{NetworkContext, NetworkError};
use crate::error::{SoapResult, ThaumicError, ThaumicResult};
use crate::events::{EventEmitter, NetworkEvent, NetworkHealth, SonosEvent, TopologyEvent};
use crate::mdns_advertise::{self, MdnsAdvertiserHandle};
use crate::protocol_constants::{
    SERVER_NO_PORT, SPEAKERS_NOT_RESPONDING, SPEAKERS_UNREACHABLE, SPEAKERS_UPNP_DISABLED,
};
use crate::runtime::TokioSpawner;
use crate::services::speaker_monitor::monitor::MemberChangeSink;
use crate::services::speaker_monitor::topology_diff::summarize;
use crate::services::speaker_monitor::{MemberChange, TopologyDiff};
use crate::sonos::discovery::{probe_speaker_by_ip, Speaker};
use crate::sonos::gena::{GenaError, GenaResult, GenaSubscriptionManager};
use crate::sonos::soap::SoapError;
use crate::sonos::subscription_arbiter::SubscriptionArbiter;
use crate::sonos::traits::SonosTopology;
use crate::sonos::types::{HouseholdTopology, TransportState, ZoneGroup, ZoneGroupSnapshot};
use crate::sonos::SonosService;
use crate::sonos::SonosTopologyClient;
use crate::state::{
    load_remembered_speakers, save_remembered_speakers, ManualSpeakerConfig, SonosState,
};

/// How long reading a speaker's transport state may take (see
/// [`read_unheard_transport`]).
const TRANSPORT_READ_TIMEOUT: Duration = Duration::from_secs(2);

/// How long the known speakers have to answer, when discovery has not just
/// found them. Speakers that are switched off never do, and neither the room
/// list nor a refresh should wait out a whole SOAP timeout for them.
const KNOWN_SPEAKERS_TIMEOUT: Duration = Duration::from_secs(3);

/// How long the other known speakers have to answer over UPnP, once one has
/// refused because it is off, before port 1443 is tried: the one refusal can be
/// another household's.
const OTHERS_ANSWER_WITHIN: Duration = Duration::from_secs(1);

/// How long after each answer that settles nothing the groups are read again,
/// until one does. Speakers can disagree for about 15 s after a regroup.
const REREAD_DELAYS: [Duration; 3] = [
    Duration::from_secs(2),
    Duration::from_secs(4),
    Duration::from_secs(8),
];

/// The re-reads of the groups since the last complete answer.
#[derive(Default)]
struct Rereads {
    /// How many of [`REREAD_DELAYS`] have been used.
    asked: usize,
    /// When the next one is due, if one is waiting.
    due: Option<tokio::time::Instant>,
}

/// Current network health state with reason. Clients take `Ok` without rooms
/// for a search still running, so one that finds no speaker, or none that can
/// be read, must report a problem. One that finds a speaker without any groups
/// need not: they are read again soon (`REREAD_DELAYS`), then at each refresh.
#[derive(Debug, Clone)]
pub struct NetworkHealthState {
    /// Current health status.
    pub health: NetworkHealth,
    /// Reason for the current health status (if degraded).
    pub reason: Option<String>,
}

impl Default for NetworkHealthState {
    fn default() -> Self {
        Self {
            health: NetworkHealth::Ok,
            reason: None,
        }
    }
}

/// Configuration for the topology monitor.
pub struct TopologyMonitorConfig {
    /// Interval between automatic topology refreshes (seconds).
    pub topology_refresh_interval_secs: u64,
    /// Network configuration (port, local IP).
    pub network: NetworkContext,
    /// Notifier for manual refresh requests.
    pub refresh_notify: Arc<Notify>,
    /// Shared HTTP client for probing manual speaker IPs.
    pub http_client: Client,
    /// Task spawner for background tasks.
    pub spawner: TokioSpawner,
    /// Shared mDNS advertisement slot, re-registered when the local address changes.
    pub mdns_advertiser: MdnsAdvertiserHandle,
    /// Where household changes concerning a speaker fetching one of our
    /// streams are sent, for its timeline in the speaker monitor.
    pub member_changes: Option<MemberChangeSink>,
    /// Called each time the household's groups have been read and stored.
    pub on_groups: Option<GroupsHook>,
    /// The rooms a regroup of ours has just moved into a group (see
    /// [`OwnMovesHook`]).
    pub own_moves: Option<OwnMovesHook>,
}

/// What to call when the household's groups have been read.
pub type GroupsHook = Arc<dyn Fn() + Send + Sync>;

/// Each room a regroup of ours has just moved into another room's group. A read
/// of the groups can trail such a move by seconds, more so one from another
/// speaker, and still show the room leading a group of its own. A promoted
/// room's move is to lead itself: any read that shows it leading a group has
/// shown it.
pub type OwnMoves = HashMap<String, OwnMove>;

/// Where a regroup of ours has moved a room (see [`OwnMoves`]).
#[derive(Debug, Clone)]
pub struct OwnMove {
    /// The UUID of the coordinator it follows now.
    pub coordinator_uuid: String,
    /// When it was moved.
    pub at: tokio::time::Instant,
    /// Sonos moved it along as the cast changed leader. It was told nothing
    /// itself, so it can trail the move too. A room that was told knows at once,
    /// and one whose new leader was told, over port 1443, knows before that one
    /// does (8 joins, 2027-01-02).
    pub carried: bool,
}

/// Where the topology monitor takes [`OwnMoves`] from.
pub type OwnMovesHook = Arc<dyn Fn() -> OwnMoves + Send + Sync>;

/// Whether `groups` shows the speaker at `ip` in the group led by
/// `coordinator_uuid`.
fn follows(groups: &[ZoneGroup], ip: &str, coordinator_uuid: &str) -> bool {
    groups
        .iter()
        .any(|g| g.coordinator_uuid == coordinator_uuid && g.members.iter().any(|m| m.ip == ip))
}

/// The room to hear about regroups from, or `None` when one of the
/// `subscribed` speakers is a room that can be heard already. Chosen from the
/// groups, not from what discovery found: a Boost or Bridge is in no group and
/// reports few regroups, if any.
fn room_to_subscribe<'a>(
    groups: &'a [ZoneGroup],
    heard: &HashSet<String>,
    subscribed: &[String],
) -> Option<&'a str> {
    let rooms = speaker_ips_from_groups(groups);
    if subscribed
        .iter()
        .any(|ip| rooms.contains(ip) && heard.contains(ip))
    {
        return None;
    }
    groups
        .iter()
        .map(|group| group.coordinator_ip.as_str())
        .find(|ip| heard.contains(*ip))
}

/// The speakers a search says can be heard: those it `found`, as a room that is
/// switched off stays in the groups for some minutes, or all the `current` ones
/// when it found no coordinator.
fn heard_from(
    groups: &[ZoneGroup],
    found: HashSet<String>,
    current: &HashSet<String>,
) -> HashSet<String> {
    if groups.iter().any(|g| found.contains(&g.coordinator_ip)) {
        found
    } else {
        current.clone()
    }
}

/// Clamps a topology refresh interval to a period `tokio::time::interval` accepts.
///
/// A zero period makes `tokio::time::interval` panic, which under the release
/// profile's `panic = "abort"` takes the whole process down, so a misconfigured
/// interval is clamped (with a warning) instead of trusted.
fn clamp_refresh_interval_secs(secs: u64) -> u64 {
    if secs == 0 {
        log::warn!("[TopologyMonitor] topology_refresh_interval_secs is 0; clamping to 1 second");
        1
    } else {
        secs
    }
}

/// Decides whether a completed full refresh should raise the degraded banner.
///
/// The signal is cached transport state: we can see groups, we hold
/// subscriptions on their coordinators, and yet not one of them has ever told
/// us what it is doing. Cached state is kept for as long as a speaker stays in
/// the topology, so a working system that simply has nothing playing keeps its
/// last known states and stays healthy — and, just as importantly, rebuilding
/// every subscription (after an address change, say) does not raise the banner
/// during the seconds it takes the first NOTIFY to come back.
///
/// The first discovery is exempt: nothing has had time to report yet.
fn refresh_looks_degraded(
    was_first_discovery: bool,
    has_groups: bool,
    has_subscriptions: bool,
    transport_states_empty: bool,
) -> bool {
    !was_first_discovery && has_groups && has_subscriptions && transport_states_empty
}

/// Asks the speaker at `ip` what its transport is doing. `None` if that is what
/// was last heard of it, if it does not say, or if an event came meanwhile,
/// which is newer.
pub(super) async fn read_unheard_transport<S: SonosTopology + ?Sized>(
    sonos: &S,
    sonos_state: &SonosState,
    ip: &str,
) -> Option<TransportState> {
    let since = sonos_state.transport_heard_at(ip);
    let read = tokio::time::timeout(TRANSPORT_READ_TIMEOUT, sonos.read_transport_state(ip)).await;
    let state = read.ok().flatten()?;
    let recorded = sonos_state.transport_states.get(ip).map(|s| *s);
    if recorded == Some(state) || sonos_state.transport_heard_at(ip) != since {
        return None;
    }
    log::info!("[Transport] {ip} reads {state:?}, not the {recorded:?} recorded for it");
    Some(state)
}

/// Collects every speaker IP that appears in a zone group topology.
///
/// A refresh without discovery has no SSDP result to take live speaker IPs
/// from, and a search can miss speakers, so they come from group membership:
/// every playable speaker (coordinator, slave or satellite) is listed as a
/// member of exactly one group. Zone bridges are absent from both, and never
/// hold per-speaker state.
fn speaker_ips_from_groups(groups: &[ZoneGroup]) -> HashSet<String> {
    groups
        .iter()
        .flat_map(|group| {
            group
                .members
                .iter()
                .map(|member| member.ip.clone())
                .chain(std::iter::once(group.coordinator_ip.clone()))
        })
        .collect()
}

/// The addresses of the rooms in `groups`, in order. Not of a speaker that is
/// part of another's room (a Sub, a surround, the second of a stereo pair): it
/// is no use for asking about the household.
fn room_addrs(groups: &[ZoneGroup]) -> Vec<Ipv4Addr> {
    let rooms = groups.iter().flat_map(|group| {
        let members = group.members.iter().filter(|member| !member.invisible);
        members
            .map(|member| &member.ip)
            .chain(std::iter::once(&group.coordinator_ip))
    });
    let addrs: BTreeSet<Ipv4Addr> = rooms.filter_map(|ip| ip.parse().ok()).collect();
    addrs.into_iter().collect()
}

/// The device a change is placed by: the primary for a satellite change
/// (the satellite may no longer be listed), otherwise its subject.
fn anchor_uuid(change: &MemberChange) -> &str {
    match change {
        MemberChange::SatelliteMissing { primary_uuid, .. }
        | MemberChange::SatelliteReturned { primary_uuid, .. } => primary_uuid,
        other => other.subject_uuid(),
    }
}

/// Addresses of the speakers a change concerns, as far as `household` still
/// lists them: the anchor device, the member it is bonded to (for a
/// satellite) and its group's coordinator, whichever of them fetch audio.
fn related_ips(household: &HouseholdTopology, change: &MemberChange) -> Vec<IpAddr> {
    let anchor = anchor_uuid(change);
    let mut ips: Vec<IpAddr> = Vec::new();
    for group in &household.groups {
        for member in &group.members {
            let bonded = member.satellites.iter().find(|s| s.device.uuid == anchor);
            if member.device.uuid != anchor && bonded.is_none() {
                continue;
            }
            let coordinator = household.device(&group.coordinator_uuid);
            let candidates = bonded
                .map(|s| s.device.ip.as_str())
                .into_iter()
                .chain(std::iter::once(member.device.ip.as_str()))
                .chain(coordinator.map(|c| c.ip.as_str()));
            for ip in candidates.filter_map(|ip| ip.parse::<IpAddr>().ok()) {
                if !ips.contains(&ip) {
                    ips.push(ip);
                }
            }
        }
    }
    ips
}

/// Names a device for the log: `RINCON_…(192.168.2.204) Living Room`, or
/// just its UUID when `household` no longer lists it.
fn describe_device(household: &HouseholdTopology, uuid: &str) -> String {
    match household.device(uuid) {
        Some(d) if d.zone_name.is_empty() => format!("{}({})", d.uuid, d.ip),
        Some(d) => format!("{}({}) {}", d.uuid, d.ip, d.zone_name),
        None => uuid.to_string(),
    }
}

/// The log line for one change, naming devices with their addresses and
/// rooms from the household the change was found in.
fn describe_change(household: &HouseholdTopology, change: &MemberChange) -> String {
    match change {
        MemberChange::SatelliteMissing {
            primary_uuid,
            uuid,
            role,
        } => format!(
            "HT {}: satellite {} ({}) missing",
            describe_device(household, primary_uuid),
            uuid,
            role
        ),
        MemberChange::SatelliteReturned {
            primary_uuid,
            uuid,
            role,
            after_ms,
        } => format!(
            "HT {}: satellite {} ({}) returned{}",
            describe_device(household, primary_uuid),
            describe_device(household, uuid),
            role,
            after_ms
                .map(|ms| format!(" after {}s", ms / 1000))
                .unwrap_or_default()
        ),
        MemberChange::DeviceRebooted { uuid, from, to } => format!(
            "{}: rebooted (BootSeq {} -> {})",
            describe_device(household, uuid),
            from,
            to
        ),
        MemberChange::RadioChanged {
            uuid,
            field,
            from,
            to,
        } => {
            let v = |v: &Option<u32>| v.map_or_else(|| "?".to_string(), |v| v.to_string());
            format!(
                "{}: {} {} -> {}",
                describe_device(household, uuid),
                field,
                v(from),
                v(to)
            )
        }
        MemberChange::Vanished { uuid, reason } => {
            let room = household
                .vanished
                .iter()
                .find(|v| v.uuid == *uuid)
                .and_then(|v| v.zone_name.as_deref())
                .map(|name| format!(" {name}"))
                .unwrap_or_default();
            format!(
                "{}{}: vanished{}",
                uuid,
                room,
                reason
                    .as_deref()
                    .map(|r| format!(" ({r})"))
                    .unwrap_or_default()
            )
        }
        MemberChange::MembersChanged {
            coordinator_uuid,
            joined,
            left,
        } => format!(
            "group {}: joined [{}] left [{}]",
            describe_device(household, coordinator_uuid),
            joined.join(", "),
            left.join(", ")
        ),
    }
}

/// Monitors Sonos network topology and manages GENA subscriptions.
pub struct TopologyMonitor {
    /// Sonos client for discovery and topology operations.
    sonos: Arc<dyn SonosTopologyClient>,
    gena_manager: Arc<GenaSubscriptionManager>,
    sonos_state: Arc<SonosState>,
    /// Event emitter for broadcasting network health changes.
    emitter: Arc<dyn EventEmitter>,
    /// Current network health state.
    network_health: RwLock<NetworkHealthState>,
    /// Tracks if speakers were discovered (for detecting "discovered but unreachable").
    speakers_discovered: AtomicBool,
    /// Interval between automatic topology refreshes (seconds).
    topology_refresh_interval_secs: u64,
    /// Network configuration (port, local IP).
    network: NetworkContext,
    refresh_notify: Arc<Notify>,
    /// See [`Self::read_again_unless`].
    rereads: Mutex<Rereads>,
    /// Token to signal background tasks to stop.
    cancel_token: CancellationToken,
    /// App data directory, for the speakers added by hand and those remembered.
    app_data_dir: RwLock<Option<PathBuf>>,
    /// HTTP client for probing manual speaker IPs.
    http_client: Client,
    /// Task spawner for background tasks.
    spawner: TokioSpawner,
    /// Subscription arbiter for RenderingControl/GroupRenderingControl conflict resolution.
    arbiter: Arc<SubscriptionArbiter>,
    /// Shared mDNS advertisement slot, re-registered when the local address changes.
    mdns_advertiser: MdnsAdvertiserHandle,
    /// The speakers of the last groups read, kept across refreshes and, with an
    /// app data directory, across runs.
    remembered_speaker_ips: RwLock<Vec<Ipv4Addr>>,
    /// The previous household snapshot, for naming what each refresh changed.
    topology_diff: Mutex<TopologyDiff>,
    /// Where household changes concerning a fetching speaker are sent.
    member_changes: Option<MemberChangeSink>,
    /// Called each time the household's groups have been read and stored.
    on_groups: Option<GroupsHook>,
    /// See [`TopologyMonitorConfig::own_moves`].
    own_moves: Option<OwnMovesHook>,
    /// Each move of [`Self::own_moves`] a read has shown, by room, to when
    /// the room was moved: reads from then on are trusted over it. One from a
    /// speaker further behind can still subscribe the room; the next read
    /// that shows the move drops that subscription.
    shown_moves: Mutex<HashMap<String, tokio::time::Instant>>,
    /// The address mDNS was last registered at, to tell when it must move.
    advertised_ip: Mutex<String>,
    /// The last detection failure reported, so it is logged on change only.
    detection_failure: Mutex<Option<String>>,
}

impl TopologyMonitor {
    /// Creates a new TopologyMonitor.
    ///
    /// # Arguments
    /// * `sonos` - Sonos client for discovery and topology operations
    /// * `gena_manager` - Manager for GENA subscriptions
    /// * `sonos_state` - Shared state for Sonos groups
    /// * `emitter` - Event emitter for broadcasting network health changes
    /// * `config` - Configuration for the topology monitor
    pub fn new(
        sonos: Arc<dyn SonosTopologyClient>,
        gena_manager: Arc<GenaSubscriptionManager>,
        sonos_state: Arc<SonosState>,
        emitter: Arc<dyn EventEmitter>,
        config: TopologyMonitorConfig,
        arbiter: Arc<SubscriptionArbiter>,
    ) -> Self {
        let topology_refresh_interval_secs =
            clamp_refresh_interval_secs(config.topology_refresh_interval_secs);
        let advertised_ip = Mutex::new(config.network.get_local_ip());
        Self {
            sonos,
            gena_manager,
            sonos_state,
            emitter,
            network_health: RwLock::new(NetworkHealthState::default()),
            speakers_discovered: AtomicBool::new(false),
            topology_refresh_interval_secs,
            network: config.network,
            refresh_notify: config.refresh_notify,
            rereads: Mutex::new(Rereads::default()),
            cancel_token: CancellationToken::new(),
            app_data_dir: RwLock::new(None),
            http_client: config.http_client,
            spawner: config.spawner,
            arbiter,
            mdns_advertiser: config.mdns_advertiser,
            remembered_speaker_ips: RwLock::new(Vec::new()),
            topology_diff: Mutex::new(TopologyDiff::new()),
            member_changes: config.member_changes,
            on_groups: config.on_groups,
            own_moves: config.own_moves,
            shown_moves: Mutex::new(HashMap::new()),
            advertised_ip,
            detection_failure: Mutex::new(None),
        }
    }

    /// Sets the app data directory, and takes from it the speakers remembered
    /// from the last run.
    ///
    /// Call it before [`Self::start_monitoring`], whose first search asks them
    /// for the groups.
    pub fn set_app_data_dir(&self, path: impl AsRef<Path>) {
        *self.remembered_speaker_ips.write() = load_remembered_speakers(path.as_ref());
        *self.app_data_dir.write() = Some(path.as_ref().to_path_buf());
    }

    /// Returns the app data directory if set.
    ///
    /// Returns `None` if `set_app_data_dir` has not been called or if it was
    /// called with an invalid path.
    pub fn get_app_data_dir(&self) -> Option<PathBuf> {
        self.app_data_dir.read().clone()
    }

    /// Returns a reference to the HTTP client for manual IP probing.
    pub fn http_client(&self) -> &Client {
        &self.http_client
    }

    /// Returns the current network health state.
    pub fn get_network_health(&self) -> NetworkHealthState {
        self.network_health.read().clone()
    }

    /// Whether the speakers last refused control because the household has
    /// Sonos UPnP switched off.
    fn upnp_is_off(&self) -> bool {
        self.network_health.read().reason.as_deref() == Some(SPEAKERS_UPNP_DISABLED)
    }

    /// Reports that the server could not get a port, until it does.
    pub fn report_no_port(&self) {
        self.set_network_health(NetworkHealth::Degraded, Some(SERVER_NO_PORT.to_string()));
    }

    /// Updates network health and emits an event if it or its reason changed.
    fn set_network_health(&self, health: NetworkHealth, reason: Option<String>) {
        let mut state = self.network_health.write();
        let old_health = state.health;

        if old_health != health || state.reason != reason {
            log::info!(
                "[TopologyMonitor] Network health changed: {:?} -> {:?}{}",
                old_health,
                health,
                reason
                    .as_ref()
                    .map(|r| format!(" ({})", r))
                    .unwrap_or_default()
            );
            state.health = health;
            state.reason = reason.clone();

            let timestamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64;

            self.emitter.emit_network(NetworkEvent::HealthChanged {
                health,
                reason,
                timestamp,
            });
        } else {
            log::debug!("[TopologyMonitor] Health unchanged: {:?}", health);
        }
    }

    /// Triggers a manual topology refresh.
    pub fn trigger_refresh(&self) {
        self.refresh_notify.notify_one();
    }

    /// Has the groups read again soon, unless they are `settled`: a complete
    /// answer has been stored. Waiting for a refresh takes the request for it,
    /// so one that fails, or brings an incomplete answer, must say here that
    /// the groups are still wanted, or they would stay as they are until the
    /// next event or the interval.
    ///
    /// Only a complete answer starts [`REREAD_DELAYS`] afresh, so no number of
    /// events can keep the re-reads going.
    ///
    /// Over port 1443 only a failure or an answer without groups is told apart:
    /// the snapshot there does not say when a group was left out.
    fn read_again_unless(&self, settled: bool) {
        let mut rereads = self.rereads.lock();
        if settled {
            *rereads = Rereads::default();
        } else if rereads.due.is_none() {
            if let Some(delay) = REREAD_DELAYS.get(rereads.asked) {
                log::info!("[TopologyMonitor] Reading the groups again in {delay:?}");
                rereads.asked += 1;
                rereads.due = Some(tokio::time::Instant::now() + *delay);
            }
        }
    }

    /// Returns once a re-read is due, taking it. Waited for by the monitor's
    /// own loop, so that shutdown and a complete answer both call it off.
    async fn reread_due(&self) {
        let due = self.rereads.lock().due;
        match due {
            Some(due) => tokio::time::sleep_until(due).await,
            None => std::future::pending().await,
        }
        self.rereads.lock().due = None;
    }

    /// Returns once a refresh has been asked for, taking the request.
    #[cfg(test)]
    pub(crate) async fn refresh_asked(&self) {
        self.refresh_notify.notified().await;
    }

    /// Starts the GENA renewal background task.
    pub fn start_renewal_task(&self) {
        self.gena_manager.clone().start_renewal_task(&self.spawner);
    }

    /// Starts the background topology monitor.
    ///
    /// This spawns a task that:
    /// - Periodically discovers speakers and updates zone groups
    /// - Manages GENA subscriptions for all discovered speakers
    /// - Handles IP changes by re-subscribing
    /// - Responds to manual refresh requests
    /// - Stops at once on [`Self::stop_monitoring`], even part way through a refresh
    pub fn start_monitoring(self: Arc<Self>) {
        let spawner = self.spawner.clone();
        spawner.spawn(async move {
            // Wherever it is: a search takes seconds, and one that ends after the
            // shutdown would go on to ask speakers and subscribe to them.
            self.cancel_token.run_until_cancelled(self.monitor()).await;
            log::info!("[TopologyMonitor] Monitoring stopped");
        });
    }

    /// The loop [`Self::start_monitoring`] runs, which never ends by itself.
    async fn monitor(&self) {
        // Wait for the server to bind its port, which the GENA callback URL needs. It may
        // have bound already: a fast start binds before this task first runs.
        self.network.wait_until_bound().await;
        if self.network_health.read().reason.as_deref() == Some(SERVER_NO_PORT) {
            self.set_network_health(NetworkHealth::Ok, None);
        }

        log::info!(
            "[TopologyMonitor] GENA callback URL: {}",
            self.network.gena_callback_url()
        );

        let mut interval =
            tokio::time::interval(Duration::from_secs(self.topology_refresh_interval_secs));
        // Keep at least one interval between full refreshes: a burst of topology
        // events (each one iteration of this loop) must not leave a pile of missed
        // ticks that then fire back to back.
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            let is_manual_refresh = tokio::select! {
                _ = interval.tick() => false,
                _ = self.refresh_notify.notified() => {
                    log::info!("[TopologyMonitor] Manual refresh triggered");
                    true
                }
                _ = self.reread_due() => true,
            };

            // Check for IP changes (e.g., laptop moved networks, VPN up or down).
            // Nothing is unsubscribed here: every existing subscription now
            // holds a callback URL we no longer answer on, and the
            // reconciliation below drops exactly those at the moment it can
            // replace them — rather than leaving us with none at all if this
            // refresh turns out to fail.
            self.sync_local_ip(&self.known_speaker_ips());

            // Manual refreshes (sync session join/unjoin, GENA topology events, a
            // lost subscription) use the quick path that skips SSDP discovery (~5s)
            // and goes straight to SOAP (~300ms). It reconciles subscriptions and
            // cached state exactly like the full refresh, and deliberately leaves
            // the periodic interval alone so a stream of topology events cannot
            // keep pushing the full refresh out of reach.
            // Falls back to full refresh if quick path fails (no known speakers, etc).
            if is_manual_refresh {
                match self.quick_refresh_zone_groups().await {
                    Ok(()) => {
                        log::info!("[TopologyMonitor] Quick refresh succeeded");
                        continue;
                    }
                    Err(e) => {
                        log::warn!(
                            "[TopologyMonitor] Quick refresh failed ({}), falling back to full refresh",
                            e
                        );
                    }
                }
            }

            if let Err(e) = self.refresh_topology().await {
                self.read_again_unless(false);
                match &e {
                    ThaumicError::SpeakerNotFound(_) => {
                        log::debug!("[TopologyMonitor] No speakers discovered");
                    }
                    // Said once, with the setting, when the speakers first
                    // refused; every refresh after would only repeat it.
                    _ if self.upnp_is_off() => {
                        log::debug!("[TopologyMonitor] {}", e);
                    }
                    _ => {
                        log::error!("[TopologyMonitor] {}", e);
                    }
                }
            }
        }
    }

    /// Performs a lightweight zone group refresh using a known speaker IP.
    ///
    /// Skips SSDP discovery and goes straight to the SOAP `GetZoneGroupState` call,
    /// reducing refresh time from ~5s to ~300ms. Used for manual refresh triggers
    /// (e.g., after sync session join/unjoin) where we know speakers are already on
    /// the network and just need updated group topology.
    ///
    /// The fetched topology is reconciled the same way the full refresh reconciles
    /// its own: a coordinator that only exists after this refresh (a slave promoted
    /// when its coordinator left) gets its AVTransport subscription here, instead of
    /// waiting up to a full refresh interval for one.
    pub(crate) async fn quick_refresh_zone_groups(&self) -> ThaumicResult<()> {
        let snapshot = self.read_known_groups().await?;
        self.take_groups(snapshot).await;
        Ok(())
    }

    /// Reads the household's groups without discovery: from the first group's
    /// coordinator, or while there are no groups from any speaker we know of.
    async fn read_known_groups(&self) -> ThaumicResult<ZoneGroupSnapshot> {
        let coordinator = {
            let groups = self.sonos_state.groups.read();
            groups
                .first()
                .map(|g| (g.coordinator_ip.clone(), g.coordinator_uuid.clone()))
        };
        let read = async {
            match coordinator {
                Some((ip, uuid)) => {
                    log::info!(
                        "[TopologyMonitor] Quick refresh: fetching zone groups from {} (SOAP only)",
                        ip
                    );
                    self.read_groups(&ip, &uuid).await
                }
                None => self.ask_known_speakers(&[]).await.ok_or_else(|| {
                    ThaumicError::SpeakerNotFound("no known speaker has the groups".to_string())
                }),
            }
        };
        tokio::time::timeout(KNOWN_SPEAKERS_TIMEOUT, read)
            .await
            .unwrap_or_else(|_| {
                Err(ThaumicError::SpeakerNotFound(
                    "no known speaker answered in time".to_string(),
                ))
            })
    }

    /// The groups by the speaker at `ip`, with the rooms it lists in a group
    /// without a leader ([`ZoneGroupSnapshot::keep_leaderless_rooms`]).
    async fn read_all_rooms(&self, ip: &str) -> SoapResult<ZoneGroupSnapshot> {
        let mut snapshot = self.sonos.get_zone_group_state(ip).await?;
        snapshot.keep_leaderless_rooms(&self.sonos_state.groups.read());
        Ok(snapshot)
    }

    /// [`Self::read_all_rooms`], moving the household's route by the answer
    /// ([`SonosTopology::refresh_zone_groups`]). With UPnP found off, its
    /// subscriptions are forgotten, as the speakers have dropped them: still
    /// counted as held, they would not be made again once it is back.
    async fn refresh_all_rooms(&self, ip: &str, uuid: &str) -> SoapResult<ZoneGroupSnapshot> {
        self.route_decided(self.sonos.refresh_zone_groups(ip, uuid).await)
    }

    /// What [`Self::refresh_all_rooms`] makes of a `read` that decided the route.
    fn route_decided(&self, read: SoapResult<ZoneGroupSnapshot>) -> SoapResult<ZoneGroupSnapshot> {
        if !self.arbiter.route().has_gena() {
            self.gena_manager.forget_all();
        }
        let mut snapshot = read?;
        snapshot.keep_leaderless_rooms(&self.sonos_state.groups.read());
        Ok(snapshot)
    }

    /// Reads the household's groups from the speaker at `ip`, when discovery
    /// has not just found it.
    ///
    /// A reachable speaker that reports no groups at all is an error: without
    /// SSDP "network is empty" cannot be told from "bad response", and
    /// [`Self::take_groups`] would wipe every speaker's cached state on the
    /// strength of it. The caller decides what no answer means.
    ///
    /// The read also decides how the household is controlled
    /// ([`SonosTopology::refresh_zone_groups`]).
    async fn read_groups(&self, ip: &str, uuid: &str) -> ThaumicResult<ZoneGroupSnapshot> {
        let read = self.refresh_all_rooms(ip, uuid).await;
        self.answered(
            read.map_err(|e| ThaumicError::Soap(format!("reading the groups failed: {}", e)))?,
        )
    }

    /// Takes a speaker's answer to [`Self::read_groups`]: one without groups is
    /// an error, and any other clears the problem it shows to be over.
    fn answered(&self, snapshot: ZoneGroupSnapshot) -> ThaumicResult<ZoneGroupSnapshot> {
        log::info!("[TopologyMonitor] {} groups found", snapshot.groups.len());
        if snapshot.groups.is_empty() {
            return Err(ThaumicError::SpeakerNotFound(
                "the speaker returned no groups".to_string(),
            ));
        }
        // A speaker answering means that one can be reached, and that the
        // household's UPnP switch is on, or that it is off and the speakers
        // answer on port 1443 instead. It does not show that events arrive.
        let reason = self.network_health.read().reason.clone();
        let cleared = match reason.as_deref() {
            Some(SPEAKERS_NOT_RESPONDING) => !self.events_are_missing(),
            Some(_) => true,
            None => false,
        };
        if cleared {
            self.set_network_health(NetworkHealth::Ok, None);
        }
        Ok(snapshot)
    }

    /// Whether we hold subscriptions, and yet no speaker has ever reported what
    /// it is doing. Never over port 1443, where there are none to judge by.
    fn events_are_missing(&self) -> bool {
        if self.arbiter.route().is_lan() {
            return false;
        }
        let subscribed = [
            SonosService::AVTransport,
            SonosService::GroupRenderingControl,
        ]
        .into_iter()
        .any(|service| !self.gena_manager.get_subscribed_ips(service).is_empty());
        subscribed && self.sonos_state.transport_states.is_empty()
    }

    /// Stores and broadcasts the groups [`Self::read_groups`] returned, and
    /// reconciles with them.
    async fn take_groups(&self, snapshot: ZoneGroupSnapshot) {
        self.read_again_unless(snapshot.is_complete());
        let groups = snapshot.groups;

        // Update state and emit event
        {
            let mut state = self.sonos_state.groups.write();
            *state = groups.clone();
        }
        self.observe_household(snapshot.household, true);

        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.emitter.emit_topology(TopologyEvent::GroupsDiscovered {
            groups: groups.clone(),
            timestamp,
        });

        // Without SSDP the topology itself is the list of live speakers.
        let current_speaker_ips = speaker_ips_from_groups(&groups);
        let callback_url = self.network.gena_callback_url();
        self.reconcile_topology(
            &groups,
            &current_speaker_ips,
            &current_speaker_ips,
            &callback_url,
        )
        .await;
    }

    /// Asks every speaker we know of (see [`Self::known_speaker_ips`]), and any
    /// in `found`, for the groups, all at once. Returns the first answer, or
    /// `None` if there is none.
    ///
    /// They are asked on the route the household is on, and do not move it, as
    /// they are many. When they refuse because UPnP is off, the household is
    /// looked for on port 1443 through them ([`SonosTopology::refresh_refused`]):
    /// a cast begun as the run starts would otherwise have to wait for the
    /// search to end. An answer over UPnP counts for as long as that takes.
    async fn ask_known_speakers(&self, found: &[Ipv4Addr]) -> Option<ZoneGroupSnapshot> {
        let ips: BTreeSet<String> = self
            .known_speaker_ips()
            .iter()
            .chain(found)
            .map(Ipv4Addr::to_string)
            .collect();
        if ips.is_empty() {
            return None;
        }
        log::info!("[TopologyMonitor] Asking the known speakers for the groups: {ips:?}");
        let (refuse, mut refusals) = mpsc::unbounded_channel();
        let over_upnp = async move {
            let mut answers: FuturesUnordered<_> = ips
                .iter()
                .map(|ip| async move { (ip, self.read_all_rooms(ip).await) })
                .collect();
            while let Some((ip, answer)) = answers.next().await {
                match answer.map(|snapshot| self.answered(snapshot)) {
                    Ok(Ok(snapshot)) => return Some(snapshot),
                    Ok(Err(e)) => log::info!("[TopologyMonitor] {ip} has no groups: {e}"),
                    Err(SoapError::UpnpDisabled) => {
                        let _ = refuse.send(ip.clone());
                    }
                    Err(e) => {
                        log::info!("[TopologyMonitor] {ip} could not report the groups: {e}");
                    }
                }
            }
            None
        };
        let off_upnp = async {
            let mut refused = vec![refusals.recv().await?];
            let _ = tokio::time::timeout(OTHERS_ANSWER_WITHIN, async {
                while let Some(ip) = refusals.recv().await {
                    refused.push(ip);
                }
            })
            .await;
            let read = self.sonos.refresh_refused(&refused).await;
            self.answered(self.route_decided(read).ok()?).ok()
        };
        // Whichever has them first: one that ends without does not end the other.
        let groups = tokio::select! {
            biased;
            Some(snapshot) = over_upnp => Some(snapshot),
            Some(snapshot) = off_upnp => Some(snapshot),
            else => None,
        };
        if groups.is_none() {
            log::info!("[TopologyMonitor] No known speaker has the groups");
        }
        groups
    }

    /// Finds the speakers (see [`Self::find_speakers`]), and answers each
    /// refresh asked for meanwhile with a quick one. The search takes about
    /// five seconds of every refresh interval, and a regroup in the Sonos app
    /// that fell into it would otherwise only be seen once it is over.
    ///
    /// With no groups to show, as at the start of a run or after an outage, the
    /// search itself begins with such a refresh.
    ///
    /// The two are joined, not raced in one `select!`: the search collects
    /// replies against a deadline, so it must be polled during a quick refresh.
    ///
    /// Reading the groups is dropped when the search ends, as they are read next
    /// anyway, and starts afresh when another refresh is asked for: the machine
    /// may just have joined the network the speakers are on. Taking them is
    /// finished: it may be in the middle of moving subscriptions. Only shutdown
    /// drops that, and it unsubscribes from everything then.
    ///
    /// Returns the speakers, and whether a refresh was asked for that no speaker
    /// has answered.
    async fn find_speakers_following_regroups(&self) -> (Vec<Speaker>, bool) {
        let found = Notify::new();
        let search = async {
            let speakers = self.find_speakers().await;
            found.notify_one();
            speakers
        };
        let follow = async {
            let mut asked = self.sonos_state.groups.read().is_empty();
            let mut unanswered = false;
            loop {
                tokio::select! {
                    biased;
                    _ = found.notified() => return unanswered,
                    _ = self.refresh_notify.notified() => {
                        log::info!("[TopologyMonitor] Manual refresh triggered during discovery");
                        self.sync_local_ip(&self.known_speaker_ips());
                        asked = true;
                        unanswered = true;
                    }
                    _ = self.reread_due(), if !asked => asked = true,
                    groups = self.read_known_groups(), if asked => {
                        asked = false;
                        match groups {
                            Ok(snapshot) => {
                                unanswered = false;
                                self.take_groups(snapshot).await;
                            }
                            Err(e) => {
                                log::info!("[TopologyMonitor] Quick refresh during discovery: {e}");
                            }
                        }
                    }
                }
            }
        };
        tokio::join!(search, follow)
    }

    /// Finds the speakers on the network: those discovery finds, and the
    /// manually configured ones that answer.
    async fn find_speakers(&self) -> Vec<Speaker> {
        let mut speakers = match self.sonos.discover_speakers().await {
            Ok(speakers) => {
                log::info!(
                    "[TopologyMonitor] Discovery found {} speakers",
                    speakers.len()
                );
                speakers
            }
            Err(e) => {
                log::warn!(
                    "[TopologyMonitor] Discovery failed: {} (speakers_discovered={})",
                    e,
                    self.speakers_discovered.load(Ordering::Relaxed)
                );
                // Discovery failed, but we might still have manual speakers to try
                Vec::new()
            }
        };

        // Probe manual speaker IPs
        let manual_speakers = self.probe_manual_speakers().await;
        if !manual_speakers.is_empty() {
            log::info!(
                "[TopologyMonitor] Probed {} manual speaker(s)",
                manual_speakers.len()
            );
            // Merge manual speakers with auto-discovered, avoiding duplicates by UUID
            let existing_uuids: HashSet<String> = speakers.iter().map(|s| s.uuid.clone()).collect();
            for speaker in manual_speakers {
                if !existing_uuids.contains(&speaker.uuid) {
                    speakers.push(speaker);
                }
            }
        }
        speakers
    }

    /// Performs a single topology refresh cycle.
    ///
    /// Discovers speakers, fetches zone groups, updates state, and syncs subscriptions.
    /// When the search finds no room, the speakers already known are asked for the
    /// groups, which are cleared only if none of them answers either.
    /// Tracks network health based on discovery and communication success.
    ///
    /// Address detection is re-run as soon as discovery has found anything,
    /// against the speakers it found, and before the groups are published or a
    /// single subscription is made. At launch nothing is known yet, so the
    /// address picked then is a guess from the interface list alone - and on a
    /// machine whose default route runs through a VPN adapter the filter does
    /// not recognise, it is the tunnel's. Waiting for the next pass of the loop
    /// to correct it would build the first round of subscriptions, and any
    /// stream cast in the meantime, on an address no speaker can reach.
    async fn refresh_topology(&self) -> ThaumicResult<()> {
        log::info!(
            "[TopologyMonitor] Refreshing topology (speakers_discovered={})",
            self.speakers_discovered.load(Ordering::Relaxed)
        );

        // Read before any speaker is asked, as an answer sets health back to Ok.
        // The event check below must not take the still empty transport states
        // for no reply.
        let upnp_was_off = self.upnp_is_off();

        // Phase 1: find the speakers, following regroups meanwhile
        let (speakers, unanswered) = self.find_speakers_following_regroups().await;

        // Now that we know where the speakers are, advertise the address they
        // can reach, before anything below builds a URL from it.
        let discovered: Vec<Ipv4Addr> = speakers.iter().filter_map(|s| s.ip.parse().ok()).collect();
        if !discovered.is_empty() {
            self.sync_local_ip(&discovered);
        }
        let callback_url = self.network.gena_callback_url();

        // Phase 2: read the groups from a room. Network infrastructure devices
        // (Boost, Bridge) are in no group and return empty topology data.
        let was_first_discovery = !self.speakers_discovered.swap(true, Ordering::Relaxed);
        let snapshot = match speakers.iter().find(|s| !s.is_infrastructure_device()) {
            Some(room) => self.read_found_groups(room).await?,
            None => {
                let ask = self.ask_known_speakers(&discovered);
                match tokio::time::timeout(KNOWN_SPEAKERS_TIMEOUT, ask).await {
                    Ok(Some(snapshot)) => snapshot,
                    _ => {
                        self.clear_groups(!was_first_discovery);
                        // The search may have begun on the network before, so one that
                        // a refresh was asked of is made again, not left to the interval.
                        if unanswered {
                            self.trigger_refresh();
                        }
                        return Err(ThaumicError::SpeakerNotFound(
                            "no speakers discovered".to_string(),
                        ));
                    }
                }
            }
        };

        self.read_again_unless(!snapshot.groups.is_empty() && snapshot.is_complete());

        // A search can miss speakers that are in the groups, and those must keep
        // their cached state: Sonos only reports it again when it changes.
        let found: HashSet<String> = speakers.iter().map(|s| s.ip.clone()).collect();
        let mut current_speaker_ips = speaker_ips_from_groups(&snapshot.groups);
        current_speaker_ips.extend(found.iter().cloned());

        let groups: Vec<ZoneGroup> = snapshot.groups;

        // Update stored groups and broadcast to clients
        {
            let mut state = self.sonos_state.groups.write();
            *state = groups.clone();
            log::debug!(
                "[TopologyMonitor] Updated state with {} groups",
                state.len()
            );
        }
        self.observe_household(snapshot.household, false);

        // Broadcast groups update to WebSocket clients and Tauri frontend
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.emitter.emit_topology(TopologyEvent::GroupsDiscovered {
            groups: groups.clone(),
            timestamp,
        });

        // Clean up stale state and sync subscriptions with the current topology
        let heard = heard_from(&groups, found, &current_speaker_ips);
        self.reconcile_topology(&groups, &current_speaker_ips, &heard, &callback_url)
            .await;

        // Over port 1443 the groups just read are the proof of contact, and
        // there are no subscriptions to judge events by.
        if self.arbiter.route().is_lan() {
            self.set_network_health(NetworkHealth::Ok, None);
            return Ok(());
        }

        let av_sub_count = self
            .gena_manager
            .get_subscribed_ips(SonosService::AVTransport)
            .len();
        let grc_sub_count = self
            .gena_manager
            .get_subscribed_ips(SonosService::GroupRenderingControl)
            .len();
        let zgt_sub_count = self
            .gena_manager
            .get_subscribed_ips(SonosService::ZoneGroupTopology)
            .len();

        log::debug!(
            "[TopologyMonitor] Subscriptions: {} AVTransport, {} GroupRenderingControl, {} ZoneGroupTopology",
            av_sub_count,
            grc_sub_count,
            zgt_sub_count
        );

        // Check communication health: if we have groups and subscriptions but no transport states,
        // speakers likely can't reach our callback URL (VPN, firewall, etc.)
        let has_subscriptions = av_sub_count > 0 || grc_sub_count > 0;
        let transport_states_empty = self.sonos_state.transport_states.is_empty();
        let has_groups = !groups.is_empty();

        if refresh_looks_degraded(
            was_first_discovery || upnp_was_off,
            has_groups,
            has_subscriptions,
            transport_states_empty,
        ) {
            log::warn!(
                "[TopologyMonitor] Communication issue: have {} groups and {} subscriptions but no transport states",
                groups.len(),
                av_sub_count + grc_sub_count
            );
            self.set_network_health(
                NetworkHealth::Degraded,
                Some(SPEAKERS_NOT_RESPONDING.to_string()),
            );
        } else if has_groups && !transport_states_empty {
            // Everything is working - set health to Ok
            self.set_network_health(NetworkHealth::Ok, None);
        }
        // On first discovery, don't set health yet - give time for events to arrive

        Ok(())
    }

    /// Clears the groups and reports the speakers as unreachable.
    fn clear_groups(&self, was_previously_discovered: bool) {
        self.speakers_discovered.store(false, Ordering::Relaxed);
        log::warn!(
            "[TopologyMonitor] No speakers found (was_previously_discovered={})",
            was_previously_discovered
        );

        self.sonos_state.groups.write().clear();
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.emitter.emit_topology(TopologyEvent::GroupsDiscovered {
            groups: Vec::new(),
            timestamp,
        });

        // Warn about potential VPN/firewall issues
        self.set_network_health(
            NetworkHealth::Degraded,
            Some(SPEAKERS_UNREACHABLE.to_string()),
        );
    }

    /// Reads the household's groups from the `room` a search found, and
    /// reports a refusal or a failure as network health.
    async fn read_found_groups(&self, room: &Speaker) -> ThaumicResult<ZoneGroupSnapshot> {
        let upnp_was_off = self.upnp_is_off();
        log::info!(
            "[TopologyMonitor] Fetching zone groups from {} ({}) (SOAP call)...",
            room.ip,
            room.name
        );
        match self.refresh_all_rooms(&room.ip, &room.uuid).await {
            Ok(snapshot) => {
                log::info!(
                    "[TopologyMonitor] SOAP succeeded: {} groups found",
                    snapshot.groups.len()
                );
                if upnp_was_off {
                    self.set_network_health(NetworkHealth::Ok, None);
                }
                Ok(snapshot)
            }
            Err(SoapError::UpnpDisabled) => {
                // The switch is per household, so one refusal speaks for all.
                // Port 1443 refused too, or the refusal would not be here.
                if !upnp_was_off {
                    log::warn!(
                        "[TopologyMonitor] {} refused control: UPnP is switched off for this \
                         Sonos household. Switch it on in the Sonos app: Account > Privacy & \
                         Security > Connection Security > UPnP",
                        room.ip
                    );
                }
                self.set_network_health(
                    NetworkHealth::Degraded,
                    Some(SPEAKERS_UPNP_DISABLED.to_string()),
                );
                Err(SoapError::UpnpDisabled.into())
            }
            Err(e) => {
                log::error!(
                    "[TopologyMonitor] SOAP failed: {} - setting health to Degraded",
                    e
                );
                // Discovery worked but communication failed - this is the VPN/firewall scenario
                self.set_network_health(
                    NetworkHealth::Degraded,
                    Some(SPEAKERS_NOT_RESPONDING.to_string()),
                );
                Err(e.into())
            }
        }
    }

    /// Compares a freshly fetched household with the previous one and reports
    /// what changed.
    ///
    /// Each change is logged (at warn when it points at trouble), sent to
    /// clients as [`TopologyEvent::MemberChanged`], and added to the timeline
    /// of every speaker it concerns that is fetching one of our streams: the
    /// device itself, the home-theatre primary it is bonded to, and its
    /// group's coordinator. A summary line follows each refresh prompted by a
    /// topology event (`after_event`), saying `unchanged` when nothing was.
    ///
    /// Only SOAP answers come here; GENA topology bodies can be stale.
    ///
    /// The subscriptions on a speaker that has rebooted are forgotten, as it
    /// has forgotten them, so that [`Self::reconcile_topology`] makes them
    /// again.
    fn observe_household(&self, household: HouseholdTopology, after_event: bool) {
        if household.groups.is_empty() {
            // Over port 1443 only the groups are read.
            self.sonos_state.remember_group_uuids();
            return;
        }
        self.sonos_state.remember_uuids(&household);
        let mut diff = self.topology_diff.lock();
        let first = diff.current().is_none();
        let changes = diff.observe(household, Instant::now());
        let Some(household) = diff.current() else {
            return;
        };

        if first {
            let (satellites, missing) = household.satellite_counts();
            log::info!(
                "[Topology] Household: {} group(s), {} device(s), {} satellite(s) ({} missing), \
                 {} vanished",
                household.groups.len(),
                household.devices().count(),
                satellites,
                missing,
                household.vanished.len()
            );
        } else if after_event {
            log::info!("[Topology] After topology event: {}", summarize(&changes));
        } else if changes.is_empty() {
            log::debug!("[Topology] Refresh: unchanged");
        } else {
            log::info!("[Topology] Refresh: {}", summarize(&changes));
        }

        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        for change in changes {
            let related = related_ips(household, &change);
            let streams: Vec<String> = match &self.member_changes {
                Some(sink) => {
                    let mut streams: Vec<String> = related
                        .iter()
                        .flat_map(|ip| sink.streams_fetched_by(*ip))
                        .collect();
                    streams.sort_unstable();
                    streams.dedup();
                    streams
                }
                None => Vec::new(),
            };
            let casting = if streams.is_empty() {
                String::new()
            } else {
                format!(" (casting stream={})", streams.join(","))
            };
            let line = describe_change(household, &change);
            if change.is_warning() {
                log::warn!("[Topology] {}{}", line, casting);
            } else {
                log::info!("[Topology] {}{}", line, casting);
            }

            if let Some(sink) = &self.member_changes {
                for ip in &related {
                    sink.record(*ip, change.clone());
                }
            }
            let speaker_ip = household
                .device(change.subject_uuid())
                .map(|d| d.ip.clone());
            if let (MemberChange::DeviceRebooted { .. }, Some(ip)) = (&change, &speaker_ip) {
                self.gena_manager.forget_by_ip(ip);
            }
            self.emitter.emit_topology(TopologyEvent::MemberChanged {
                change,
                speaker_ip,
                timestamp,
            });
        }
    }

    /// Speaker addresses we already know about, for choosing which of our own
    /// addresses to advertise.
    ///
    /// Two sources, because either can be the only one: the discovered topology
    /// is what we have once anything has worked, and a manually configured
    /// speaker is exactly the case where SSDP never worked. At first launch both
    /// are empty, which is what the detector's block ranking is for.
    ///
    /// The speakers of the last groups read are remembered, and stand in for
    /// the topology while there is none. [`Self::refresh_topology`] clears the
    /// groups when no speaker answers, as when Wi-Fi drops or the speakers are
    /// switched off. Without this, one such round would silently demote address
    /// selection to first-launch behaviour, move the advertised address to a
    /// bridge on the same block, and re-advertise mDNS and rebuild every
    /// subscription against an address no speaker can reach, then flip back on
    /// the round after. Addresses that were right a refresh ago are better
    /// evidence than none; when the machine really has moved networks they
    /// simply match no candidate and the ranking decides as before.
    fn known_speaker_ips(&self) -> Vec<Ipv4Addr> {
        let mut ips = room_addrs(&self.sonos_state.groups.read());
        if ips.is_empty() {
            ips = self.remembered_speaker_ips.read().clone();
        } else {
            *self.remembered_speaker_ips.write() = ips.clone();
        }

        if let Some(dir) = self.app_data_dir.read().clone() {
            ips.extend(
                ManualSpeakerConfig::load(&dir)
                    .speaker_ips
                    .iter()
                    .filter_map(|ip| ip.parse::<Ipv4Addr>().ok()),
            );
        }

        ips.sort_unstable();
        ips.dedup();
        ips
    }

    /// Re-runs address detection against `speaker_ips` and adopts the result.
    ///
    /// Called at the top of every pass of the monitoring loop with the speakers
    /// we already know about, and again by [`Self::refresh_topology`] with the
    /// speakers it has just discovered. A failure keeps the address already
    /// advertised, and is logged once per distinct failure rather than once per
    /// tick: a host with no acceptable interface stays in that state for its
    /// whole life, and a warning every refresh interval buries the log.
    ///
    /// Whatever moved the address - this detection, or the playback path pulling
    /// it onto a speaker's subnet - the mDNS record is moved with it. Existing
    /// subscriptions are left for [`Self::reconcile_topology`], which drops the
    /// ones built on the old callback at the moment it can replace them.
    ///
    /// # Returns
    /// Whether the advertised address changed.
    fn sync_local_ip(&self, speaker_ips: &[Ipv4Addr]) -> bool {
        let previous = self.network.get_local_ip();
        match self.network.detect_ip(speaker_ips) {
            Ok(detected) => {
                if self.detection_failure.lock().take().is_some() {
                    log::info!(
                        "[TopologyMonitor] Local IP detection recovered: {}",
                        detected
                    );
                }
                if detected != previous {
                    log::warn!(
                        "[TopologyMonitor] Local IP changed: {} -> {}. Re-subscribing...",
                        previous,
                        detected
                    );
                    self.network.set_local_ip(detected);
                }
            }
            // Explicit mode (headless server) configures the advertise
            // address, so there is nothing to detect and nothing to report.
            Err(NetworkError::NoDetector) => {}
            Err(e) => {
                let message = e.to_string();
                let mut failure = self.detection_failure.lock();
                if failure.as_ref() != Some(&message) {
                    log::warn!(
                        "[TopologyMonitor] Local IP detection failed, still advertising {}: {}",
                        previous,
                        message
                    );
                    *failure = Some(message);
                } else {
                    log::debug!(
                        "[TopologyMonitor] Local IP detection still failing, advertising {}",
                        previous
                    );
                }
            }
        }

        let current = self.network.get_local_ip();
        let mut advertised = self.advertised_ip.lock();
        if *advertised == current {
            return false;
        }
        *advertised = current;
        drop(advertised);
        self.readvertise_mdns();
        true
    }

    /// The callback URL to retry a rejected subscription with, if there is a
    /// better one than `rejected_callback`.
    ///
    /// A speaker answering SUBSCRIBE with 412 Precondition Failed has refused
    /// the request as sent, and the only part of it that changes between
    /// attempts is the callback. So detection is re-run against the speakers we
    /// know about plus the one that refused, and a callback on the address that
    /// produces is returned when it differs. `None` means detection agrees with
    /// the rejected callback, and retrying it now would only be refused again.
    fn corrected_callback_after_rejection(
        &self,
        speaker_ip: &str,
        rejected_callback: &str,
    ) -> Option<String> {
        let mut speakers = self.known_speaker_ips();
        if let Ok(ip) = speaker_ip.parse::<Ipv4Addr>() {
            speakers.push(ip);
        }
        self.sync_local_ip(&speakers);
        let corrected = self.network.gena_callback_url();
        (corrected != rejected_callback).then_some(corrected)
    }

    /// Subscribes `ip` to `service`, retrying once with a corrected callback URL
    /// when the speaker rejects the first one with 412.
    ///
    /// When the address does change, a refresh is also requested so every
    /// other subscription made in this pass with the old callback is rebuilt
    /// promptly, rather than a full refresh interval later.
    async fn subscribe_with_recovery(
        &self,
        ip: &str,
        service: SonosService,
        callback_url: &str,
    ) -> GenaResult<()> {
        let result = self
            .gena_manager
            .subscribe(ip.to_string(), service, callback_url.to_string())
            .await;
        let Err(GenaError::SubscriptionFailed(412)) = result else {
            return result;
        };
        let Some(corrected) = self.corrected_callback_after_rejection(ip, callback_url) else {
            return result;
        };

        log::warn!(
            "[TopologyMonitor] {} rejected {:?} callback {} (412); retrying with {}",
            ip,
            service,
            callback_url,
            corrected
        );
        self.refresh_notify.notify_one();
        self.gena_manager
            .subscribe(ip.to_string(), service, corrected)
            .await
    }

    /// Re-registers the mDNS advertisement at the current address and port.
    ///
    /// The advertisement is registered once when the server binds; without this
    /// a process launched while a VPN was up would advertise the tunnel address
    /// for its whole lifetime. Best-effort and non-fatal, like all mDNS here.
    /// Before the server has a port there is nothing to advertise: the bind
    /// registers the record itself, at whatever address is current by then.
    fn readvertise_mdns(&self) {
        if self.network.get_port() == 0 {
            return;
        }
        mdns_advertise::advertise(
            &self.mdns_advertiser,
            &self.network.get_local_ip(),
            self.network.get_port(),
        );
    }

    /// Ends what [`Self::start_monitoring`] started, for good.
    pub fn stop_monitoring(&self) {
        self.cancel_token.cancel();
    }

    /// Whether [`Self::stop_monitoring`] was called.
    #[cfg(test)]
    pub(crate) fn has_stopped(&self) -> bool {
        self.cancel_token.is_cancelled()
    }

    /// Cleans up all GENA subscriptions and stops background tasks (for graceful shutdown).
    pub async fn shutdown(&self) {
        log::info!("[TopologyMonitor] Initiating shutdown");
        self.stop_monitoring();
        self.gena_manager.shutdown().await;
    }

    /// Probes manually configured speaker IPs and returns valid speakers.
    ///
    /// Loads IPs from ManualSpeakerConfig and probes each in parallel.
    /// Invalid/unreachable IPs are logged and skipped.
    async fn probe_manual_speakers(&self) -> Vec<Speaker> {
        let app_data_dir = match self.app_data_dir.read().clone() {
            Some(path) => path,
            None => {
                log::debug!("[TopologyMonitor] App data dir not set, skipping manual speakers");
                return Vec::new();
            }
        };

        let config = ManualSpeakerConfig::load(&app_data_dir);
        if config.speaker_ips.is_empty() {
            return Vec::new();
        }

        log::debug!(
            "[TopologyMonitor] Probing {} manual speaker IP(s)",
            config.speaker_ips.len()
        );

        // Probe all IPs in parallel
        let futures: Vec<_> = config
            .speaker_ips
            .iter()
            .map(|ip| {
                let ip = ip.clone();
                let client = self.http_client.clone();
                async move {
                    match probe_speaker_by_ip(&client, &ip).await {
                        Ok(speaker) => {
                            log::debug!(
                                "[TopologyMonitor] Manual IP {} is valid: {}",
                                ip,
                                speaker.name
                            );
                            Some(speaker)
                        }
                        Err(e) => {
                            log::warn!("[TopologyMonitor] Manual IP {} probe failed: {}", ip, e);
                            None
                        }
                    }
                }
            })
            .collect();

        let results = join_all(futures).await;
        results.into_iter().flatten().collect()
    }

    // ─────────────────────────────────────────────────────────────────────────────
    // Subscription Management Helpers
    // ─────────────────────────────────────────────────────────────────────────────

    /// Reconciles cached speaker state and GENA subscriptions with a topology snapshot.
    ///
    /// Shared by the full and the quick refresh path, so a topology change picked up
    /// by the quick path leaves subscriptions correct for *every* current coordinator
    /// (several clients can be casting to different groups at once), not just the
    /// groups snapshot handed to the UI.
    ///
    /// Cheap to run on every topology event: subscribing and unsubscribing are both
    /// skipped for IPs already in the desired state, so an event that changed nothing
    /// costs a handful of map lookups and no network I/O.
    ///
    /// # Arguments
    /// * `groups` - Zone groups just fetched from a speaker
    /// * `current_speaker_ips` - Every speaker IP believed to still be on the network
    /// * `heard` - Those that regroups can be heard from now (see [`heard_from`])
    /// * `callback_url` - GENA callback URL for new subscriptions
    async fn reconcile_topology(
        &self,
        groups: &[ZoneGroup],
        current_speaker_ips: &HashSet<String>,
        heard: &HashSet<String>,
        callback_url: &str,
    ) {
        let coordinator_ips = self.coordinator_ips(groups);

        self.keep_remembered_speakers(groups);

        if let Some(on_groups) = &self.on_groups {
            on_groups();
        }

        // Clean up stale state entries for speakers that left the network
        self.sonos_state.cleanup_stale_entries(current_speaker_ips);

        // Over port 1443 there is no GENA: every subscription would be
        // refused, and the speakers report over their sockets instead. Only
        // a cast's state is reported there, so the other rooms' is read.
        if self.arbiter.route().is_lan() {
            self.correct_stale_transport(&coordinator_ips).await;
            return;
        }

        // Drop subscriptions that name an address we no longer advertise, before
        // the steps below rebuild them against the one we do.
        self.rebuild_stale_callback_subscriptions(callback_url)
            .await;

        self.ensure_topology_subscription(groups, heard, callback_url)
            .await;

        self.sync_coordinator_subscriptions(&coordinator_ips, callback_url)
            .await;

        // Cleanup stale subscriptions (coordinators that disappeared or were demoted)
        self.cleanup_stale_subscriptions(&coordinator_ips).await;

        self.arbiter.ensure_sync_sessions(callback_url).await;
    }

    /// The coordinators of `groups`, but for a room a regroup of ours has just
    /// moved into another group (see [`OwnMoves`]) while no read has shown
    /// the move yet: `groups` trails it. Such a room is not subscribed as a
    /// coordinator, and loses the subscriptions it had as one. Once a read
    /// has shown the move, or the move is no longer trusted over a read, a
    /// room that `groups` shows leading a group is subscribed: someone may
    /// have taken it out in the Sonos app.
    fn coordinator_ips(&self, groups: &[ZoneGroup]) -> HashSet<String> {
        let moves = self
            .own_moves
            .as_ref()
            .map(|own_moves| own_moves())
            .unwrap_or_default();
        let mut shown = self.shown_moves.lock();
        shown.retain(|ip, at| moves.get(ip).is_some_and(|moved| moved.at == *at));
        for (ip, moved) in &moves {
            if follows(groups, ip, &moved.coordinator_uuid) {
                shown.insert(ip.clone(), moved.at);
            }
        }
        groups
            .iter()
            .map(|g| &g.coordinator_ip)
            .filter(|ip| {
                let trails = moves
                    .get(*ip)
                    .is_some_and(|moved| shown.get(*ip) != Some(&moved.at));
                if trails {
                    log::info!(
                        "[TopologyMonitor] {ip} leads a group in this read, which trails our \
                         move of it into another; not taken for a coordinator"
                    );
                }
                !trails
            })
            .cloned()
            .collect()
    }

    /// Keeps the addresses of the speakers in `groups` on disk for the next
    /// run, if they changed. No groups says nothing, so the last ones stay.
    fn keep_remembered_speakers(&self, groups: &[ZoneGroup]) {
        let Some(dir) = self.get_app_data_dir() else {
            return;
        };
        let ips = room_addrs(groups);
        if ips.is_empty() || ips == load_remembered_speakers(&dir) {
            return;
        }
        if let Err(e) = save_remembered_speakers(&dir, &ips) {
            log::warn!("[TopologyMonitor] Could not keep the speakers for the next run: {e}");
        }
    }

    /// Drops subscriptions whose callback address is not the one we advertise now.
    ///
    /// This is the escape from the state that forced a server restart. A
    /// subscription carries the callback URL it was created with and never
    /// re-sends it - a GENA RENEW carries only the SID and needs only outbound
    /// reachability - so one built while we advertised an address the speakers
    /// cannot reach renews successfully forever while delivering nothing, and
    /// `subscribe()` short-circuits on the existing (ip, service) pair, so it
    /// blocks its own replacement. A stored address that differs from the
    /// current one is proof of exactly that, with no counting, no timing, and
    /// nothing for an idle-but-healthy system to trip.
    ///
    /// The caller rebuilds them immediately afterwards.
    async fn rebuild_stale_callback_subscriptions(&self, callback_url: &str) {
        self.gena_manager
            .unsubscribe_stale_callbacks(callback_url)
            .await;
    }

    /// Ensures a ZoneGroupTopology subscription exists on a room (see
    /// [`room_to_subscribe`]).
    async fn ensure_topology_subscription(
        &self,
        groups: &[ZoneGroup],
        heard: &HashSet<String>,
        callback_url: &str,
    ) {
        let subscribed = self
            .gena_manager
            .get_subscribed_ips(SonosService::ZoneGroupTopology);
        let Some(ip) = room_to_subscribe(groups, heard, &subscribed) else {
            return;
        };

        match self
            .subscribe_with_recovery(ip, SonosService::ZoneGroupTopology, callback_url)
            .await
        {
            Ok(()) => {
                log::info!(
                    "[TopologyMonitor] Subscribed to ZoneGroupTopology on {}",
                    ip
                );
            }
            Err(e) => {
                log::error!(
                    "[TopologyMonitor] Failed to subscribe to ZoneGroupTopology on {}: {}",
                    ip,
                    e
                );
            }
        }
    }

    /// Ensures subscriptions exist for the given IPs and service.
    ///
    /// Subscribes to the specified service on any IPs that aren't already subscribed.
    async fn ensure_subscriptions<'a, I>(
        &self,
        ips: I,
        service: SonosService,
        callback_url: &str,
    ) -> Vec<String>
    where
        I: Iterator<Item = &'a str>,
    {
        let mut subscribed = Vec::new();
        for ip in ips {
            if !self.gena_manager.is_subscribed(ip, service) {
                match self
                    .subscribe_with_recovery(ip, service, callback_url)
                    .await
                {
                    Ok(()) => {
                        log::info!("[TopologyMonitor] Subscribed to {:?} on {}", service, ip);
                        subscribed.push(ip.to_string());
                    }
                    Err(e) => {
                        log::error!(
                            "[TopologyMonitor] Failed to subscribe to {:?} on {}: {}",
                            service,
                            ip,
                            e
                        );
                    }
                }
            }
        }
        subscribed
    }

    /// Reads the transport state of each speaker just subscribed to
    /// AVTransport, or on port 1443 of each coordinator without a cast, and
    /// reports the state it reads as GENA would when it differs from the one
    /// recorded (or none is).
    ///
    /// A speaker's AVTransport subscription goes while it follows another
    /// room, so the state recorded for it stays whatever it last reported
    /// (a room joined to a cast reports PLAYING). When it leads again it is
    /// subscribed afresh, and the first event that should replace that state
    /// is lost when it reaches the callback before the subscribe reply is
    /// handled (its SID is not known yet); Sonos then sends nothing until
    /// the transport changes. A room removed from a cast would read as
    /// playing, so as in use, with nothing on it.
    ///
    /// A room that has only ever followed another has nothing recorded, and
    /// can lead with music of its own: a coordinator that joins a cast hands
    /// its group's music to the room it leaves behind. With that room's first
    /// event lost it would read as free while it plays, so it is read too.
    ///
    /// On port 1443 nothing reports a room that has no cast of ours: one whose
    /// cast ended would go on reading as playing, and another app's music
    /// would never show.
    ///
    /// While nothing at all is recorded on UPnP, every speaker is left to its
    /// events: an empty cache is how a refresh tells that no event reaches us
    /// (see [`refresh_looks_degraded`]), and a read would hide that. An event
    /// that arrives during the read is newer, and wins.
    async fn correct_stale_transport(&self, ips: impl IntoIterator<Item = &String>) {
        if self.arbiter.route().has_gena() && self.sonos_state.transport_states.is_empty() {
            return;
        }
        let reads = ips.into_iter().map(|ip| async move {
            let read = read_unheard_transport(self.sonos.as_ref(), &self.sonos_state, ip).await;
            if let Some(state) = read {
                self.gena_manager
                    .report(SonosEvent::transport_read(ip.clone(), state));
            }
        });
        join_all(reads).await;
    }

    /// Subscribes to AVTransport and GroupRenderingControl on coordinators.
    ///
    /// Only coordinators support AVTransport subscriptions. Satellites (Sub, surrounds)
    /// and bridges (Boost) return 503 errors when subscription is attempted.
    ///
    /// GroupRenderingControl is skipped for speakers that have RenderingControl subscriptions,
    /// indicating they're in an active sync session managed by StreamCoordinator. This prevents
    /// dual subscriptions that cause volume event race conditions.
    async fn sync_coordinator_subscriptions(
        &self,
        coordinator_ips: &HashSet<String>,
        callback_url: &str,
    ) {
        // Log new coordinator discoveries
        for ip in coordinator_ips {
            if !self
                .gena_manager
                .is_subscribed(ip, SonosService::AVTransport)
            {
                log::info!("[TopologyMonitor] New coordinator discovered: {}", ip);
            }
        }

        // Subscribe to AVTransport (playback state) on coordinators only
        let subscribed = self
            .ensure_subscriptions(
                coordinator_ips.iter().map(String::as_str),
                SonosService::AVTransport,
                callback_url,
            )
            .await;
        self.correct_stale_transport(&subscribed).await;

        // Subscribe to GroupRenderingControl (volume/mute) via the arbiter,
        // which handles sync session conflicts (skips speakers with RC active).
        for ip in coordinator_ips {
            self.arbiter.ensure_group_rendering(ip, callback_url).await;
        }
    }

    /// Unsubscribes from coordinators that are no longer in the topology.
    ///
    /// This handles both disappeared speakers and demoted coordinators (satellites).
    /// Only unsubscribes AVTransport and GroupRenderingControl (TopologyMonitor-owned).
    /// RenderingControl is managed by SubscriptionArbiter for sync sessions.
    async fn cleanup_stale_subscriptions(&self, coordinator_ips: &HashSet<String>) {
        let subscribed_av_ips: HashSet<String> = self
            .gena_manager
            .get_subscribed_ips(SonosService::AVTransport)
            .into_iter()
            .collect();

        let stale: Vec<String> = subscribed_av_ips
            .difference(coordinator_ips)
            .cloned()
            .collect();

        for ip in stale {
            log::info!(
                "[TopologyMonitor] Speaker {} is no longer a coordinator, unsubscribing AVTransport and GroupRenderingControl",
                ip
            );
            // Only unsubscribe services owned by TopologyMonitor (not RenderingControl).
            self.gena_manager
                .unsubscribe_by_ip_and_service(&ip, SonosService::AVTransport)
                .await;
            self.gena_manager
                .unsubscribe_by_ip_and_service(&ip, SonosService::GroupRenderingControl)
                .await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::harness::within;

    use std::sync::Mutex;

    use async_trait::async_trait;

    use crate::error::DiscoveryResult;
    use crate::events::{LatencyEvent, SonosEvent, StreamEvent};
    use crate::sonos::types::{
        HouseholdDevice, HouseholdGroup, HouseholdMember, TransportState, ZoneGroupMember,
        ZoneGroupSnapshot,
    };

    /// Topology client that serves a canned zone group list, and a
    /// household that tests can swap between refreshes.
    ///
    /// It can also discover a fixed set of speakers, and record the address
    /// being advertised at the moment it is asked for zone groups: that call
    /// comes after discovery and before any subscription is made, so it shows
    /// which callback the first subscriptions are built on.
    struct StubTopologyClient {
        groups: Arc<Mutex<Vec<ZoneGroup>>>,
        household: Arc<Mutex<HouseholdTopology>>,
        speakers: Vec<Speaker>,
        network: Option<NetworkContext>,
        ip_at_soap: Arc<Mutex<Option<String>>>,
        /// While set, zone group reads are refused as by a household with
        /// Sonos UPnP switched off.
        upnp_off: Arc<AtomicBool>,
        /// When set, a search ends only once this is notified.
        search_ends: Option<Arc<Notify>>,
        /// When each zone group read was made.
        reads: Arc<Mutex<Vec<tokio::time::Instant>>>,
    }

    /// An address where nothing ever answers [`StubTopologyClient`].
    const DEAD_IP: Ipv4Addr = Ipv4Addr::new(192, 168, 1, 99);

    /// The address of a Sonos Boost, which answers with no groups.
    const BOOST_IP: &str = "192.168.1.98";

    impl StubTopologyClient {
        fn new(groups: Vec<ZoneGroup>, household: Arc<Mutex<HouseholdTopology>>) -> Self {
            Self {
                groups: Arc::new(Mutex::new(groups)),
                household,
                speakers: Vec::new(),
                network: None,
                ip_at_soap: Arc::new(Mutex::new(None)),
                upnp_off: Arc::new(AtomicBool::new(false)),
                search_ends: None,
                reads: Arc::default(),
            }
        }
    }

    #[async_trait]
    impl crate::sonos::traits::SonosTopology for StubTopologyClient {
        async fn get_zone_group_state(&self, ip: &str) -> SoapResult<ZoneGroupSnapshot> {
            self.reads.lock().unwrap().push(tokio::time::Instant::now());
            if ip == DEAD_IP.to_string() {
                std::future::pending::<()>().await;
            }
            if let Some(network) = &self.network {
                *self.ip_at_soap.lock().unwrap() = Some(network.get_local_ip());
            }
            if self.upnp_off.load(Ordering::Relaxed) {
                return Err(SoapError::UpnpDisabled);
            }
            Ok(ZoneGroupSnapshot {
                groups: if ip == BOOST_IP {
                    Vec::new()
                } else {
                    self.groups.lock().unwrap().clone()
                },
                household: self.household.lock().unwrap().clone(),
            })
        }
    }

    #[async_trait]
    impl crate::sonos::traits::SonosDiscovery for StubTopologyClient {
        async fn discover_speakers(&self) -> DiscoveryResult<Vec<Speaker>> {
            if let Some(end) = &self.search_ends {
                end.notified().await;
            }
            Ok(self.speakers.clone())
        }

        async fn identify_speaker(&self, ip: &str) -> DiscoveryResult<Speaker> {
            Ok(speaker(ip, "RINCON_A"))
        }
    }

    /// Event emitter that records the topology and network events it is handed.
    struct CollectingEmitter {
        topology: Mutex<Vec<TopologyEvent>>,
        network: Mutex<Vec<NetworkEvent>>,
    }

    impl CollectingEmitter {
        fn new() -> Self {
            Self {
                topology: Mutex::new(Vec::new()),
                network: Mutex::new(Vec::new()),
            }
        }

        /// The `(health, reason)` of every `HealthChanged` emitted, in order.
        fn health_changes(&self) -> Vec<(NetworkHealth, Option<String>)> {
            self.network
                .lock()
                .unwrap()
                .iter()
                .filter_map(|event| match event {
                    NetworkEvent::HealthChanged { health, reason, .. } => {
                        Some((*health, reason.clone()))
                    }
                    _ => None,
                })
                .collect()
        }
    }

    impl EventEmitter for CollectingEmitter {
        fn emit_stream(&self, _event: StreamEvent) {}
        fn emit_sonos(&self, _event: SonosEvent) {}
        fn emit_network(&self, event: NetworkEvent) {
            self.network.lock().unwrap().push(event);
        }
        fn emit_topology(&self, event: TopologyEvent) {
            self.topology.lock().unwrap().push(event);
        }
        fn emit_latency(&self, _event: LatencyEvent) {}
    }

    /// Builds a single-speaker group (the shape of an ungrouped room).
    fn group(coordinator_ip: &str, uuid: &str) -> ZoneGroup {
        ZoneGroup {
            id: format!("{}:1", uuid),
            name: format!("Room {}", coordinator_ip),
            coordinator_uuid: uuid.to_string(),
            coordinator_ip: coordinator_ip.to_string(),
            members: vec![ZoneGroupMember {
                uuid: uuid.to_string(),
                ip: coordinator_ip.to_string(),
                zone_name: format!("Room {}", coordinator_ip),
                model: "One".to_string(),
                invisible: false,
            }],
        }
    }

    /// Creates a monitor whose quick refresh returns `groups`.
    ///
    /// The GENA client uses a 1ms timeout so subscribe attempts against speakers
    /// that do not exist fail immediately instead of blocking on TCP retries.
    fn create_monitor(
        groups: Vec<ZoneGroup>,
        sonos_state: Arc<SonosState>,
        emitter: Arc<dyn EventEmitter>,
    ) -> TopologyMonitor {
        create_monitor_with_household(
            groups,
            Arc::new(Mutex::new(HouseholdTopology::default())),
            sonos_state,
            emitter,
        )
    }

    /// Creates a monitor whose quick refresh returns `groups` and whatever
    /// `household` holds at the time.
    fn create_monitor_with_household(
        groups: Vec<ZoneGroup>,
        household: Arc<Mutex<HouseholdTopology>>,
        sonos_state: Arc<SonosState>,
        emitter: Arc<dyn EventEmitter>,
    ) -> TopologyMonitor {
        create_monitor_with_client(
            StubTopologyClient::new(groups, household),
            NetworkContext::for_test(),
            sonos_state,
            emitter,
        )
    }

    /// Creates a monitor around `client`, advertising through `network`.
    fn create_monitor_with_client(
        client: StubTopologyClient,
        network: NetworkContext,
        sonos_state: Arc<SonosState>,
        emitter: Arc<dyn EventEmitter>,
    ) -> TopologyMonitor {
        let http_client = Client::builder()
            .timeout(Duration::from_millis(1))
            .build()
            .unwrap();
        let (gena_manager, _rx) = GenaSubscriptionManager::new(http_client.clone());
        let gena_manager = Arc::new(gena_manager);
        let arbiter = Arc::new(SubscriptionArbiter::new(Arc::clone(&gena_manager)));
        TopologyMonitor::new(
            Arc::new(client),
            gena_manager,
            sonos_state,
            emitter,
            TopologyMonitorConfig {
                topology_refresh_interval_secs: 30,
                network,
                refresh_notify: Arc::new(Notify::new()),
                http_client,
                spawner: TokioSpawner::new(tokio::runtime::Handle::current()),
                mdns_advertiser: crate::mdns_advertise::advertiser_handle(),
                member_changes: None,
                on_groups: None,
                own_moves: None,
            },
            arbiter,
        )
    }

    /// Creates a monitor whose search finds one speaker, and ends only once
    /// the returned handle is notified.
    fn create_searching_monitor(
        groups: Vec<ZoneGroup>,
        sonos_state: Arc<SonosState>,
        emitter: Arc<dyn EventEmitter>,
    ) -> (TopologyMonitor, Arc<Notify>) {
        create_searching_monitor_on(NetworkContext::for_test(), groups, sonos_state, emitter)
    }

    /// A [`create_searching_monitor`] advertising through `network`.
    fn create_searching_monitor_on(
        network: NetworkContext,
        groups: Vec<ZoneGroup>,
        sonos_state: Arc<SonosState>,
        emitter: Arc<dyn EventEmitter>,
    ) -> (TopologyMonitor, Arc<Notify>) {
        let search_ends = Arc::new(Notify::new());
        let mut client =
            StubTopologyClient::new(groups, Arc::new(Mutex::new(HouseholdTopology::default())));
        client.speakers = vec![speaker("192.168.1.10", "RINCON_A")];
        client.search_ends = Some(Arc::clone(&search_ends));
        let monitor = create_monitor_with_client(client, network, sonos_state, emitter);
        (monitor, search_ends)
    }

    #[test]
    fn zero_refresh_interval_is_clamped_to_one_second() {
        assert_eq!(clamp_refresh_interval_secs(0), 1);
    }

    #[test]
    fn valid_refresh_interval_is_unchanged() {
        assert_eq!(clamp_refresh_interval_secs(1), 1);
        assert_eq!(clamp_refresh_interval_secs(30), 30);
    }

    #[test]
    fn a_refresh_with_subscriptions_but_nothing_reported_is_degraded() {
        // Groups are visible and their coordinators are subscribed, yet not one
        // speaker has ever said what it is doing: they cannot reach us.
        assert!(refresh_looks_degraded(false, true, true, true));
    }

    #[test]
    fn an_address_change_does_not_raise_the_banner_on_a_healthy_system() {
        // Reconciliation has just rebuilt every subscription against the new
        // callback URL and the first NOTIFY is still in flight, microseconds
        // later. Cached transport state from before the change is still there,
        // so nothing is reported to the user.
        assert!(!refresh_looks_degraded(false, true, true, false));
    }

    #[test]
    fn the_first_discovery_is_never_degraded() {
        // Subscriptions were created moments ago in this same refresh.
        assert!(!refresh_looks_degraded(true, true, true, true));
    }

    #[test]
    fn nothing_to_listen_to_is_not_degraded() {
        assert!(!refresh_looks_degraded(false, true, false, true));
        assert!(!refresh_looks_degraded(false, false, true, true));
    }

    #[test]
    fn speaker_ips_cover_every_member_of_every_group() {
        let mut grouped = group("192.168.1.10", "RINCON_A");
        grouped.members.push(ZoneGroupMember {
            uuid: "RINCON_B".to_string(),
            ip: "192.168.1.11".to_string(),
            zone_name: "Kitchen".to_string(),
            model: "One".to_string(),
            invisible: false,
        });
        let groups = vec![grouped, group("192.168.1.20", "RINCON_C")];

        let ips = speaker_ips_from_groups(&groups);

        assert_eq!(ips.len(), 3);
        assert!(ips.contains("192.168.1.10"));
        assert!(ips.contains("192.168.1.11"));
        assert!(ips.contains("192.168.1.20"));
    }

    #[test]
    fn regroups_are_heard_from_a_room_not_from_a_boost() {
        let boost = "192.168.1.5".to_string();
        let gone = group("192.168.1.10", "RINCON_A");
        let room = group("192.168.1.20", "RINCON_C");
        let found = HashSet::from([boost.clone(), room.coordinator_ip.clone()]);
        let groups = [gone, room];

        // A room that discovery found, even when the Boost is subscribed.
        for subscribed in [vec![], vec![boost]] {
            assert_eq!(
                room_to_subscribe(&groups, &found, &subscribed),
                Some("192.168.1.20")
            );
        }
        // A room that left the network no longer counts; one still there does.
        let on = |ip: &str| room_to_subscribe(&groups, &found, &[ip.to_string()]);
        assert_eq!(on("192.168.1.10"), Some("192.168.1.20"));
        assert_eq!(on("192.168.1.20"), None);
    }

    #[test]
    fn a_room_the_search_misses_is_not_relied_on_for_regroups() {
        let groups = [
            group("192.168.1.10", "RINCON_A"),
            group("192.168.1.20", "RINCON_C"),
        ];
        let current = speaker_ips_from_groups(&groups);
        let on_a = ["192.168.1.10".to_string()];
        let next = |found: &[&str]| {
            let found = found.iter().map(ToString::to_string).collect();
            let heard = heard_from(&groups, found, &current);
            room_to_subscribe(&groups, &heard, &on_a).map(str::to_string)
        };

        assert_eq!(next(&["192.168.1.20"]), Some("192.168.1.20".to_string()));
        assert_eq!(next(&["192.168.1.10", "192.168.1.20"]), None);
        // A search that found no room says nothing about any of them.
        assert_eq!(next(&[]), None);
        assert_eq!(next(&["192.168.1.5"]), None);
    }

    #[tokio::test]
    async fn quick_refresh_replaces_groups_and_emits() {
        let sonos_state = Arc::new(SonosState::default());
        *sonos_state.groups.write() = vec![group("192.168.1.10", "RINCON_A")];
        let emitter = Arc::new(CollectingEmitter::new());

        let monitor = create_monitor(
            vec![
                group("192.168.1.10", "RINCON_A"),
                group("192.168.1.20", "RINCON_C"),
            ],
            Arc::clone(&sonos_state),
            Arc::clone(&emitter) as Arc<dyn EventEmitter>,
        );

        monitor.quick_refresh_zone_groups().await.unwrap();

        assert_eq!(sonos_state.groups.read().len(), 2);
        assert_eq!(emitter.topology.lock().unwrap().len(), 1);
    }

    /// Proves: a refresh asked for while discovery is searching reads the
    /// groups at once, and the full refresh still completes afterwards.
    #[tokio::test]
    async fn a_regroup_during_discovery_is_seen_before_the_search_ends() {
        let sonos_state = Arc::new(SonosState::default());
        *sonos_state.groups.write() = vec![group("192.168.1.10", "RINCON_A")];
        let emitter = Arc::new(CollectingEmitter::new());
        let (monitor, search_ends) = create_searching_monitor(
            vec![
                group("192.168.1.10", "RINCON_A"),
                group("192.168.1.20", "RINCON_C"),
            ],
            Arc::clone(&sonos_state),
            Arc::clone(&emitter) as Arc<dyn EventEmitter>,
        );
        let reads = || emitter.topology.lock().unwrap().len();

        let regroup = async {
            monitor.trigger_refresh();
            while reads() == 0 {
                tokio::task::yield_now().await;
            }
            assert_eq!(sonos_state.groups.read().len(), 2);
            search_ends.notify_one();
        };
        let (refreshed, ()) = within("the regroup to be seen during the search", async {
            tokio::join!(monitor.refresh_topology(), regroup)
        })
        .await;

        refreshed.unwrap();
        assert_eq!(reads(), 2, "the full refresh reads the groups itself");
    }

    /// Proves: a network joined during a search that shows no rooms brings them
    /// back before the search ends, on the new address, although the question
    /// the search began with is still waiting on the network before.
    #[tokio::test]
    async fn a_refresh_during_a_search_asks_again_on_the_network_just_joined() {
        let network = tunnel_network();
        let sonos_state = Arc::new(SonosState::default());
        let (monitor, search_ends) = create_searching_monitor_on(
            network.clone(),
            vec![group("192.168.2.204", "RINCON_A")],
            Arc::clone(&sonos_state),
            Arc::new(CollectingEmitter::new()),
        );
        *monitor.remembered_speaker_ips.write() = vec![DEAD_IP];

        let joined = async {
            for _ in 0..20 {
                tokio::task::yield_now().await;
            }
            assert!(sonos_state.groups.read().is_empty());
            *monitor.remembered_speaker_ips.write() = vec![Ipv4Addr::new(192, 168, 2, 204)];
            monitor.trigger_refresh();
            while sonos_state.groups.read().is_empty() {
                tokio::task::yield_now().await;
            }
            assert_eq!(network.get_local_ip(), "192.168.2.50");
            search_ends.notify_one();
        };
        let (refreshed, ()) = within("the rooms during the search", async {
            tokio::join!(monitor.refresh_topology(), joined)
        })
        .await;

        refreshed.unwrap();
    }

    /// Proves: when no speaker answers a refresh asked for during a search, and
    /// the search finds none either, one more is asked for. A search that no
    /// refresh was asked of leaves the next to the interval.
    #[tokio::test(start_paused = true)]
    async fn a_refresh_no_speaker_answered_is_asked_for_again_after_the_search() {
        for asked in [true, false] {
            let sonos_state = Arc::new(SonosState::default());
            *sonos_state.groups.write() = vec![group(&DEAD_IP.to_string(), "RINCON_A")];
            let search_ends = Arc::new(Notify::new());
            let mut client =
                StubTopologyClient::new(vec![], Arc::new(Mutex::new(HouseholdTopology::default())));
            client.search_ends = Some(Arc::clone(&search_ends));
            let monitor = create_monitor_with_client(
                client,
                NetworkContext::for_test(),
                sonos_state,
                Arc::new(CollectingEmitter::new()),
            );

            if asked {
                monitor.trigger_refresh();
            }
            let end_search = async {
                tokio::time::sleep(KNOWN_SPEAKERS_TIMEOUT * 2).await;
                search_ends.notify_one();
            };
            let (refreshed, ()) = tokio::join!(monitor.refresh_topology(), end_search);
            assert!(refreshed.is_err());

            let again = monitor.refresh_notify.notified();
            let again = tokio::time::timeout(Duration::from_secs(1), again).await;
            assert_eq!(again.is_ok(), asked);
        }
    }

    /// Proves: an answer ends "not responding" at once, as after a VPN goes off,
    /// unless it was reported for events that still do not arrive.
    #[tokio::test]
    async fn an_answer_ends_not_responding_unless_events_are_missing() {
        for events_missing in [false, true] {
            let sonos_state = Arc::new(SonosState::default());
            let monitor = create_monitor(
                vec![group("192.168.1.10", "RINCON_A")],
                sonos_state,
                Arc::new(CollectingEmitter::new()),
            );
            if events_missing {
                monitor
                    .gena_manager
                    .insert_for_test("192.168.1.10", SonosService::AVTransport, "");
            }
            monitor.set_network_health(
                NetworkHealth::Degraded,
                Some(SPEAKERS_NOT_RESPONDING.to_string()),
            );

            monitor
                .read_groups("192.168.1.10", "RINCON_A")
                .await
                .unwrap();

            let reason = monitor.get_network_health().reason;
            assert_eq!(reason.is_some(), events_missing);
        }
    }

    /// Proves: a Boost that answers without groups does not count as a speaker
    /// that can be reached, so the problem stays while the rooms are off.
    #[tokio::test]
    async fn an_answer_without_groups_leaves_the_problem() {
        let sonos_state = Arc::new(SonosState::default());
        let emitter = Arc::new(CollectingEmitter::new());
        let monitor = create_unfound_monitor(BOOST_IP, vec![boost()], &sonos_state, &emitter);
        monitor.set_network_health(
            NetworkHealth::Degraded,
            Some(SPEAKERS_UNREACHABLE.to_string()),
        );

        assert!(monitor.read_groups(BOOST_IP, "RINCON_BOOST").await.is_err());

        assert_eq!(
            monitor.network_health.read().reason.as_deref(),
            Some(SPEAKERS_UNREACHABLE)
        );
    }

    /// Proves: a quick refresh gives up on a speaker that does not answer well
    /// before a SOAP call would, so that a full one can follow.
    #[tokio::test(start_paused = true)]
    async fn a_quick_refresh_does_not_wait_long_for_a_dead_speaker() {
        let sonos_state = Arc::new(SonosState::default());
        let emitter = Arc::new(CollectingEmitter::new());
        let monitor = create_unfound_monitor(&DEAD_IP.to_string(), vec![], &sonos_state, &emitter);

        let started = tokio::time::Instant::now();
        assert!(monitor.quick_refresh_zone_groups().await.is_err());

        assert_eq!(started.elapsed(), KNOWN_SPEAKERS_TIMEOUT);
        assert_eq!(sonos_state.groups.read().len(), 1);
    }

    /// Proves: before any speaker is known, a refresh asked for during the
    /// first search fails quietly and does not disturb it.
    #[tokio::test]
    async fn a_refresh_during_the_first_search_does_not_disturb_it() {
        let sonos_state = Arc::new(SonosState::default());
        let (monitor, search_ends) = create_searching_monitor(
            vec![group("192.168.1.10", "RINCON_A")],
            Arc::clone(&sonos_state),
            Arc::new(CollectingEmitter::new()),
        );

        monitor.trigger_refresh();
        let end_search = async {
            for _ in 0..20 {
                tokio::task::yield_now().await;
            }
            search_ends.notify_one();
        };
        let (refreshed, ()) = within("the first search to end", async {
            tokio::join!(monitor.refresh_topology(), end_search)
        })
        .await;

        refreshed.unwrap();
        assert_eq!(sonos_state.groups.read().len(), 1);
    }

    /// A [`create_searching_monitor`] for the one room at 192.168.1.10, whose
    /// last run kept `remembered` in the directory returned.
    fn create_returning_monitor(
        remembered: &[Ipv4Addr],
        sonos_state: &Arc<SonosState>,
    ) -> (TopologyMonitor, Arc<Notify>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        save_remembered_speakers(dir.path(), remembered).unwrap();
        let (monitor, search_ends) = create_searching_monitor(
            vec![group("192.168.1.10", "RINCON_A")],
            Arc::clone(sonos_state),
            Arc::new(CollectingEmitter::new()),
        );
        monitor.set_app_data_dir(dir.path());
        (monitor, search_ends, dir)
    }

    /// Proves: a search with no groups shown, as at the start of a run or after
    /// an outage, asks the remembered speakers and has the groups before it
    /// ends, even when a speaker added by hand does not answer.
    #[tokio::test]
    async fn a_search_with_no_groups_asks_the_remembered_speakers() {
        use crate::sonos::test_fixtures::HT_HOUSEHOLD;
        use crate::sonos::zone_groups::parse_household_topology;

        for after_outage in [false, true] {
            let sonos_state = Arc::new(SonosState::default());
            let (monitor, search_ends, dir) =
                create_returning_monitor(&[Ipv4Addr::new(192, 168, 1, 10)], &sonos_state);
            ManualSpeakerConfig::add_ip_atomic(dir.path(), DEAD_IP.to_string()).unwrap();
            if after_outage {
                monitor.observe_household(parse_household_topology(HT_HOUSEHOLD), false);
            }
            // The monitoring loop picks our own address before each refresh.
            monitor.sync_local_ip(&monitor.known_speaker_ips());

            let groups_first = async {
                while sonos_state.groups.read().is_empty() {
                    tokio::task::yield_now().await;
                }
                search_ends.notify_one();
            };
            let (refreshed, ()) = within("the groups before the search ends", async {
                tokio::join!(monitor.refresh_topology(), groups_first)
            })
            .await;

            refreshed.unwrap();
        }
    }

    /// Proves: a speaker that is part of another's room is not remembered.
    #[test]
    fn only_rooms_are_remembered() {
        let mut room = group("192.168.1.10", "RINCON_A");
        let mut surround = room.members[0].clone();
        surround.ip = "192.168.1.11".to_string();
        surround.invisible = true;
        room.members.push(surround);

        assert_eq!(room_addrs(&[room]), [Ipv4Addr::new(192, 168, 1, 10)]);
    }

    /// Proves: a remembered speaker that never answers does not hold up the
    /// refresh once the search has ended, and is forgotten for the next run.
    #[tokio::test]
    async fn a_silent_remembered_speaker_does_not_hold_up_the_refresh() {
        let sonos_state = Arc::new(SonosState::default());
        let (monitor, search_ends, dir) = create_returning_monitor(&[DEAD_IP], &sonos_state);

        search_ends.notify_one();
        within("the refresh", monitor.refresh_topology())
            .await
            .unwrap();

        assert_eq!(sonos_state.groups.read().len(), 1);
        assert_eq!(
            load_remembered_speakers(dir.path()),
            vec![Ipv4Addr::new(192, 168, 1, 10)]
        );
    }

    /// A monitor that shows the one room at `ip`, playing, and whose searches
    /// find only `found`. Only [`DEAD_IP`] does not answer.
    fn create_unfound_monitor(
        ip: &str,
        found: Vec<Speaker>,
        sonos_state: &Arc<SonosState>,
        emitter: &Arc<CollectingEmitter>,
    ) -> TopologyMonitor {
        let groups = vec![group(ip, "RINCON_A")];
        *sonos_state.groups.write() = groups.clone();
        sonos_state
            .transport_states
            .insert(ip.to_string(), TransportState::Playing);
        let mut client =
            StubTopologyClient::new(groups, Arc::new(Mutex::new(HouseholdTopology::default())));
        client.speakers = found;
        create_monitor_with_client(
            client,
            NetworkContext::for_test(),
            Arc::clone(sonos_state),
            Arc::clone(emitter) as Arc<dyn EventEmitter>,
        )
    }

    /// The Sonos Boost at [`BOOST_IP`].
    fn boost() -> Speaker {
        Speaker {
            model_name: Some("Sonos Boost".to_string()),
            ..speaker(BOOST_IP, "RINCON_BOOST")
        }
    }

    /// Proves: a search that finds nothing, only a Boost, or only some of the
    /// rooms does not clear a room that is still there, drop what it last
    /// reported, or report a problem.
    #[tokio::test]
    async fn a_search_that_misses_a_room_keeps_it() {
        for found in [
            vec![],
            vec![boost()],
            vec![speaker("192.168.1.20", "RINCON_C")],
        ] {
            let sonos_state = Arc::new(SonosState::default());
            let emitter = Arc::new(CollectingEmitter::new());
            let case = format!("{found:?}");
            let monitor = create_unfound_monitor("192.168.1.10", found, &sonos_state, &emitter);

            monitor.refresh_topology().await.unwrap();

            assert_eq!(sonos_state.groups.read().len(), 1, "{case}");
            assert!(
                sonos_state.transport_states.contains_key("192.168.1.10"),
                "{case}"
            );
            assert!(emitter.health_changes().is_empty(), "{case}");
        }
    }

    /// The household of `groups`, each given as its coordinator's UUID and its
    /// members' UUIDs.
    fn household_of(groups: &[(&str, &[&str])]) -> HouseholdTopology {
        let member = |uuid: &&str| HouseholdMember {
            device: HouseholdDevice {
                uuid: (*uuid).to_string(),
                ..Default::default()
            },
            ..Default::default()
        };
        HouseholdTopology {
            groups: groups
                .iter()
                .map(|(leader, members)| HouseholdGroup {
                    coordinator_uuid: (*leader).to_string(),
                    members: members.iter().map(member).collect(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    /// A group of A (192.168.1.10), leading it, and B (192.168.1.11).
    fn a_and_b() -> ZoneGroup {
        let mut both = group("192.168.1.10", "RINCON_A");
        both.members
            .extend(group("192.168.1.11", "RINCON_B").members);
        both
    }

    /// Each group in `state`: its coordinator, then its members.
    fn grouping(state: &SonosState) -> Vec<String> {
        let line = |g: &ZoneGroup| {
            let members: Vec<&str> = g.members.iter().map(|m| m.uuid.as_str()).collect();
            format!("{}: {}", g.coordinator_uuid, members.join(" "))
        };
        state.groups.read().iter().map(line).collect()
    }

    /// Proves: rooms a speaker lists in a group without a leader are kept, by
    /// either refresh, along with what they last reported: under the leader
    /// known for the group of that ID, else one they had that is still with
    /// them, else the first of them. It holds when no group has a leader, too
    /// (issue #469).
    #[tokio::test]
    async fn rooms_in_a_group_without_a_leader_are_kept() {
        let a = || group("192.168.1.10", "RINCON_A");
        let c = || group("192.168.1.20", "RINCON_C");
        let both: &[&str] = &["RINCON_A", "RINCON_B"];
        let cases = [
            (
                "leader still there",
                vec![c()],
                household_of(&[("RINCON_C", &["RINCON_C"]), ("", both)]),
                vec!["RINCON_C: RINCON_C", "RINCON_A: RINCON_A RINCON_B"],
            ),
            (
                "leader left",
                vec![a()],
                household_of(&[("RINCON_A", &["RINCON_A"]), ("", &["RINCON_B"])]),
                vec!["RINCON_A: RINCON_A", "RINCON_B: RINCON_B"],
            ),
            (
                "leader known by the group's ID",
                vec![],
                {
                    let all = &["RINCON_A", "RINCON_B", "RINCON_C"];
                    let mut household = household_of(&[("", all)]);
                    household.groups[0].id = "RINCON_C:1".to_string();
                    household
                },
                vec!["RINCON_C: RINCON_A RINCON_B RINCON_C"],
            ),
            (
                "no leader anywhere",
                vec![],
                household_of(&[("", both)]),
                vec!["RINCON_A: RINCON_A RINCON_B"],
            ),
        ];
        for (case, read, household, expected) in cases {
            for full in [false, true] {
                let sonos_state = Arc::new(SonosState::default());
                *sonos_state.groups.write() = vec![a_and_b(), c()];
                for ip in ["192.168.1.10", "192.168.1.11"] {
                    sonos_state
                        .transport_states
                        .insert(ip.to_string(), TransportState::Playing);
                }
                let mut client =
                    StubTopologyClient::new(read.clone(), Arc::new(Mutex::new(household.clone())));
                client.speakers = vec![speaker("192.168.1.10", "RINCON_A")];
                let monitor = create_monitor_with_client(
                    client,
                    NetworkContext::for_test(),
                    Arc::clone(&sonos_state),
                    Arc::new(CollectingEmitter::new()),
                );

                let refreshed = if full {
                    monitor.refresh_topology().await
                } else {
                    monitor.quick_refresh_zone_groups().await
                };
                refreshed.unwrap_or_else(|e| panic!("{case}, full={full}: {e}"));

                assert_eq!(grouping(&sonos_state), expected, "{case}, full={full}");
                for ip in ["192.168.1.10", "192.168.1.11"] {
                    assert!(
                        sonos_state.transport_states.contains_key(ip),
                        "{case}, full={full}: {ip}"
                    );
                }
            }
        }
    }

    /// Proves: the rooms are cleared and the problem reported when no known
    /// speaker answers either, and both are put right once one does, though
    /// the search still finds nothing.
    #[tokio::test(start_paused = true)]
    async fn the_rooms_go_when_no_speaker_answers_and_return_when_one_does() {
        let sonos_state = Arc::new(SonosState::default());
        let emitter = Arc::new(CollectingEmitter::new());
        let monitor = create_unfound_monitor(&DEAD_IP.to_string(), vec![], &sonos_state, &emitter);

        assert!(monitor.refresh_topology().await.is_err());
        assert!(sonos_state.groups.read().is_empty());

        // Nothing reported yet, so the answer alone shows that all is well.
        sonos_state.transport_states.clear();
        *monitor.remembered_speaker_ips.write() = vec![Ipv4Addr::new(192, 168, 1, 10)];
        monitor.refresh_topology().await.unwrap();

        assert_eq!(sonos_state.groups.read().len(), 1);
        assert_eq!(
            emitter.health_changes(),
            vec![
                (
                    NetworkHealth::Degraded,
                    Some("speakers_unreachable".to_string())
                ),
                (NetworkHealth::Ok, None),
            ]
        );
    }

    /// Proves: shutting down ends a search under way, so that nothing is asked
    /// of the speakers afterwards.
    #[tokio::test(start_paused = true)]
    async fn shutting_down_ends_the_search() {
        let sonos_state = Arc::new(SonosState::default());
        let (monitor, search_ends) = create_searching_monitor(
            vec![group("192.168.1.10", "RINCON_A")],
            Arc::clone(&sonos_state),
            Arc::new(CollectingEmitter::new()),
        );
        let monitor = Arc::new(monitor);
        // Time is paused, so it only moves on once every task is waiting.
        let settle = || tokio::time::sleep(Duration::from_secs(1));

        monitor.network.set_port(49400);
        Arc::clone(&monitor).start_monitoring();
        settle().await;
        within("the shutdown", monitor.shutdown()).await;
        search_ends.notify_one();
        settle().await;

        assert!(sonos_state.groups.read().is_empty());
    }

    /// A monitor's real loop on paused time, over a household of the rooms A
    /// and B. Its speakers are on loopback, where nothing listens.
    struct Loop {
        monitor: Arc<TopologyMonitor>,
        groups: Arc<Mutex<Vec<ZoneGroup>>>,
        household: Arc<Mutex<HouseholdTopology>>,
        upnp_off: Arc<AtomicBool>,
        reads: Arc<Mutex<Vec<tokio::time::Instant>>>,
        emitter: Arc<CollectingEmitter>,
        started: tokio::time::Instant,
    }

    impl Loop {
        /// Starts the loop, with the groups complete. Its searches end at once,
        /// or with `search_ends` when that is notified.
        fn start(search_ends: Option<Arc<Notify>>) -> Self {
            let household = Arc::new(Mutex::new(Self::complete()));
            let sonos_state = Arc::new(SonosState::default());
            let rooms = vec![
                group("127.0.0.10", "RINCON_A"),
                group("127.0.0.11", "RINCON_B"),
            ];
            *sonos_state.groups.write() = rooms.clone();
            let mut client = StubTopologyClient::new(rooms, Arc::clone(&household));
            client.speakers = vec![speaker("127.0.0.10", "RINCON_A")];
            client.search_ends = search_ends;
            let (upnp_off, reads) = (Arc::clone(&client.upnp_off), Arc::clone(&client.reads));
            let groups = Arc::clone(&client.groups);
            let emitter = Arc::new(CollectingEmitter::new());
            let monitor = Arc::new(create_monitor_with_client(
                client,
                NetworkContext::for_test(),
                sonos_state,
                Arc::clone(&emitter) as Arc<dyn EventEmitter>,
            ));
            monitor.network.set_port(49400);
            Arc::clone(&monitor).start_monitoring();
            Self {
                monitor,
                groups,
                household,
                upnp_off,
                reads,
                emitter,
                started: tokio::time::Instant::now(),
            }
        }

        fn complete() -> HouseholdTopology {
            household_of(&[("RINCON_A", &["RINCON_A"]), ("RINCON_B", &["RINCON_B"])])
        }

        /// Has the speakers list B in a group without a leader, or no longer.
        fn set_leaderless(&self, leaderless: bool) {
            *self.household.lock().unwrap() = if leaderless {
                household_of(&[("RINCON_A", &["RINCON_A"]), ("", &["RINCON_B"])])
            } else {
                Self::complete()
            };
        }

        /// Waits until halfway through the second `secs` after the start.
        async fn until(&self, secs: u64) {
            let at = self.started + Duration::from_millis(secs * 1000 + 500);
            tokio::time::sleep_until(at).await;
        }

        /// The seconds after the start in which the groups were read.
        fn read_in(&self) -> Vec<u64> {
            let reads = self.reads.lock().unwrap();
            let mut secs: Vec<u64> = reads
                .iter()
                .map(|at| (*at - self.started).as_secs())
                .collect();
            secs.dedup();
            secs
        }

        fn broadcasts(&self) -> usize {
            let topology = self.emitter.topology.lock().unwrap();
            let groups = |e: &&TopologyEvent| matches!(e, TopologyEvent::GroupsDiscovered { .. });
            topology.iter().filter(groups).count()
        }
    }

    /// Proves: an incomplete answer is read again after 2 s, a complete one
    /// ends that, also while a re-read is waiting, and the next incomplete
    /// answer starts from 2 s again (issue #477).
    #[tokio::test(start_paused = true)]
    async fn an_incomplete_answer_is_read_again_until_a_complete_one() {
        let run = Loop::start(None);
        run.until(0).await;

        run.set_leaderless(true);
        run.monitor.trigger_refresh(); // Read at 0.5 s, and so again at 2.5 s.
        run.until(1).await;
        run.set_leaderless(false);
        run.until(9).await;
        assert_eq!(run.read_in(), [0, 2]);
        assert_eq!(run.broadcasts(), 3, "clients are sent every answer");

        run.set_leaderless(true);
        run.monitor.trigger_refresh();
        run.until(12).await; // Read at 9.5 and 11.5 s; the next is due at 15.5 s.
        run.set_leaderless(false);
        run.monitor.trigger_refresh();
        run.until(29).await;
        assert_eq!(run.read_in(), [0, 2, 9, 11, 12]);
    }

    /// Proves: the groups are read again after 2, 4 and 8 s and then left to
    /// the interval while no answer is complete, whatever events arrive.
    #[tokio::test(start_paused = true)]
    async fn re_reads_stop_after_three_whatever_events_arrive() {
        let run = Loop::start(None);
        run.set_leaderless(true); // Before the loop first runs, at 0 s.
        run.until(3).await;
        run.monitor.trigger_refresh();
        run.until(20).await;
        run.monitor.trigger_refresh();
        run.until(29).await;

        assert_eq!(run.read_in(), [0, 2, 3, 6, 14, 20]);
    }

    /// Proves: with no speaker answering from the start, the groups are looked
    /// for again soon too, and an answer without any groups settles nothing.
    #[tokio::test(start_paused = true)]
    async fn the_first_refresh_is_tried_again_when_it_brings_no_groups() {
        for answers_empty in [true, false] {
            let run = Loop::start(None);
            let rooms = std::mem::take(&mut *run.groups.lock().unwrap());
            run.upnp_off.store(!answers_empty, Ordering::Relaxed);
            run.until(1).await;
            *run.groups.lock().unwrap() = rooms;
            run.upnp_off.store(false, Ordering::Relaxed);
            run.until(29).await;
            assert_eq!(run.read_in(), [0, 2], "empty: {answers_empty}");
            run.monitor.shutdown().await;
        }
    }

    /// Proves: a refresh asked for that fails on every path is tried again on
    /// the same schedule, so clients get the groups soon after the speakers
    /// answer; one that keeps failing is tried again three times.
    #[tokio::test(start_paused = true)]
    async fn a_failed_refresh_that_was_asked_for_is_tried_again() {
        for recovers in [true, false] {
            let run = Loop::start(None);
            run.until(0).await;
            run.upnp_off.store(true, Ordering::Relaxed);
            run.monitor.trigger_refresh();
            run.until(1).await;
            assert_eq!(run.broadcasts(), 1, "only the first refresh was answered");
            run.upnp_off.store(!recovers, Ordering::Relaxed);
            run.until(29).await;

            if recovers {
                assert_eq!((run.read_in(), run.broadcasts()), (vec![0, 2], 2));
            } else {
                assert_eq!((run.read_in(), run.broadcasts()), (vec![0, 2, 6, 14], 1));
            }
            run.monitor.shutdown().await;
        }
    }

    /// Proves: a refresh asked for, and a re-read come due, during a search
    /// are tried again too when they fail along with it.
    #[tokio::test(start_paused = true)]
    async fn a_refresh_that_fails_with_the_search_is_tried_again() {
        let search_ends = Arc::new(Notify::new());
        // An event during the search, answered by no one.
        let run = Loop::start(Some(Arc::clone(&search_ends)));
        run.until(0).await;
        run.upnp_off.store(true, Ordering::Relaxed);
        run.monitor.trigger_refresh();
        run.until(1).await;
        search_ends.notify_one();
        run.until(2).await;
        run.upnp_off.store(false, Ordering::Relaxed);
        run.until(29).await;
        assert_eq!((run.read_in(), run.broadcasts()), (vec![0, 1, 3], 1));
        run.monitor.shutdown().await;

        // An event answered incompletely, and a re-read that no one answers.
        let run = Loop::start(Some(Arc::clone(&search_ends)));
        run.set_leaderless(true);
        run.until(0).await;
        run.monitor.trigger_refresh();
        run.until(1).await;
        run.upnp_off.store(true, Ordering::Relaxed);
        run.until(3).await;
        search_ends.notify_one();
        run.until(4).await;
        run.upnp_off.store(false, Ordering::Relaxed);
        run.set_leaderless(false);
        run.until(29).await;
        assert_eq!((run.read_in(), run.broadcasts()), (vec![0, 2, 3, 7], 2));
    }

    #[tokio::test]
    async fn quick_refresh_drops_state_for_speakers_that_left() {
        // Two clients casting to two different groups, plus a speaker that has
        // since vanished from the topology.
        let sonos_state = Arc::new(SonosState::default());
        *sonos_state.groups.write() = vec![
            group("192.168.1.10", "RINCON_A"),
            group("192.168.1.20", "RINCON_C"),
            group("192.168.1.30", "RINCON_GONE"),
        ];
        sonos_state
            .transport_states
            .insert("192.168.1.10".to_string(), TransportState::Playing);
        sonos_state
            .transport_states
            .insert("192.168.1.20".to_string(), TransportState::Playing);
        sonos_state
            .transport_states
            .insert("192.168.1.30".to_string(), TransportState::Playing);
        sonos_state
            .group_volumes
            .insert("192.168.1.30".to_string(), 42);

        let monitor = create_monitor(
            vec![
                group("192.168.1.10", "RINCON_A"),
                group("192.168.1.20", "RINCON_C"),
            ],
            Arc::clone(&sonos_state),
            Arc::new(CollectingEmitter::new()) as Arc<dyn EventEmitter>,
        );

        monitor.quick_refresh_zone_groups().await.unwrap();

        // Both still-present coordinators keep their state; the departed one is dropped.
        assert!(sonos_state.transport_states.contains_key("192.168.1.10"));
        assert!(sonos_state.transport_states.contains_key("192.168.1.20"));
        assert!(!sonos_state.transport_states.contains_key("192.168.1.30"));
        assert!(!sonos_state.group_volumes.contains_key("192.168.1.30"));
    }

    #[tokio::test]
    async fn quick_refresh_keeps_state_when_topology_comes_back_empty() {
        let sonos_state = Arc::new(SonosState::default());
        *sonos_state.groups.write() = vec![group("192.168.1.10", "RINCON_A")];
        sonos_state
            .transport_states
            .insert("192.168.1.10".to_string(), TransportState::Playing);

        let monitor = create_monitor(
            Vec::new(),
            Arc::clone(&sonos_state),
            Arc::new(CollectingEmitter::new()) as Arc<dyn EventEmitter>,
        );

        assert!(monitor.quick_refresh_zone_groups().await.is_err());

        // Nothing was wiped - the full refresh path decides what to do.
        assert_eq!(sonos_state.groups.read().len(), 1);
        assert!(sonos_state.transport_states.contains_key("192.168.1.10"));
    }

    #[tokio::test]
    async fn quick_refresh_needs_a_known_speaker() {
        let sonos_state = Arc::new(SonosState::default());
        let monitor = create_monitor(
            vec![group("192.168.1.10", "RINCON_A")],
            Arc::clone(&sonos_state),
            Arc::new(CollectingEmitter::new()) as Arc<dyn EventEmitter>,
        );

        let err = monitor.quick_refresh_zone_groups().await.unwrap_err();

        assert!(matches!(err, ThaumicError::SpeakerNotFound(_)));
    }

    #[tokio::test]
    async fn nothing_is_known_before_anything_is_discovered() {
        // First launch: the detector gets an empty slice and falls back to its
        // block ranking.
        let monitor = create_monitor(
            Vec::new(),
            Arc::new(SonosState::default()),
            Arc::new(CollectingEmitter::new()) as Arc<dyn EventEmitter>,
        );

        assert!(monitor.known_speaker_ips().is_empty());
    }

    #[tokio::test]
    async fn a_lost_discovery_round_keeps_the_speakers_we_already_knew() {
        // refresh_topology clears the groups when no speaker answers, as on a
        // Wi-Fi drop, a Wi-Fi roam, or with the speakers switched off. The
        // address we advertise must not move on the strength of that: it would
        // re-advertise mDNS and rebuild every subscription against an address
        // the speakers cannot reach, then flip back on the next round.
        let sonos_state = Arc::new(SonosState::default());
        *sonos_state.groups.write() = vec![group("192.168.86.40", "RINCON_A")];

        let monitor = create_monitor(
            Vec::new(),
            Arc::clone(&sonos_state),
            Arc::new(CollectingEmitter::new()) as Arc<dyn EventEmitter>,
        );

        assert_eq!(
            monitor.known_speaker_ips(),
            vec![Ipv4Addr::new(192, 168, 86, 40)]
        );

        sonos_state.groups.write().clear();

        assert_eq!(
            monitor.known_speaker_ips(),
            vec![Ipv4Addr::new(192, 168, 86, 40)]
        );
    }

    #[tokio::test]
    async fn a_successful_discovery_replaces_what_we_remembered() {
        // The laptop really did move networks: the new topology is what counts,
        // and the old addresses must not linger and keep steering selection.
        let sonos_state = Arc::new(SonosState::default());
        *sonos_state.groups.write() = vec![group("192.168.86.40", "RINCON_A")];

        let monitor = create_monitor(
            Vec::new(),
            Arc::clone(&sonos_state),
            Arc::new(CollectingEmitter::new()) as Arc<dyn EventEmitter>,
        );
        assert_eq!(
            monitor.known_speaker_ips(),
            vec![Ipv4Addr::new(192, 168, 86, 40)]
        );

        *sonos_state.groups.write() = vec![group("10.1.2.3", "RINCON_B")];

        assert_eq!(
            monitor.known_speaker_ips(),
            vec![Ipv4Addr::new(10, 1, 2, 3)]
        );
    }

    fn member_changes(emitter: &CollectingEmitter) -> Vec<MemberChange> {
        emitter
            .topology
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                TopologyEvent::MemberChanged { change, .. } => Some(change.clone()),
                TopologyEvent::GroupsDiscovered { .. } => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn a_refresh_reports_a_satellite_that_dropped_since_the_last_one() {
        use crate::sonos::test_fixtures::{HT_HOUSEHOLD, HT_HOUSEHOLD_LR_MISSING, HT_LR_UUID};
        use crate::sonos::zone_groups::parse_household_topology;

        let sonos_state = Arc::new(SonosState::default());
        *sonos_state.groups.write() = vec![group("192.168.2.204", "RINCON_A")];
        let household = Arc::new(Mutex::new(parse_household_topology(HT_HOUSEHOLD)));
        let emitter = Arc::new(CollectingEmitter::new());
        let monitor = create_monitor_with_household(
            vec![group("192.168.2.204", "RINCON_A")],
            Arc::clone(&household),
            Arc::clone(&sonos_state),
            Arc::clone(&emitter) as Arc<dyn EventEmitter>,
        );

        monitor.quick_refresh_zone_groups().await.unwrap();
        assert!(
            member_changes(&emitter).is_empty(),
            "a healthy first snapshot has nothing to report"
        );

        *household.lock().unwrap() = parse_household_topology(HT_HOUSEHOLD_LR_MISSING);
        monitor.quick_refresh_zone_groups().await.unwrap();

        let changes = member_changes(&emitter);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].kind(), "satellite_missing");
        assert_eq!(changes[0].subject_uuid(), HT_LR_UUID);
    }

    #[tokio::test]
    async fn both_refreshes_forget_what_a_rebooted_speaker_was_subscribed_to() {
        use crate::sonos::test_fixtures::{with_device_attr, HT_HOUSEHOLD, KITCHEN_UUID};
        use crate::sonos::zone_groups::parse_household_topology;

        const KITCHEN: &str = "192.168.2.210";
        for full in [false, true] {
            let sonos_state = Arc::new(SonosState::default());
            *sonos_state.groups.write() = vec![group(KITCHEN, KITCHEN_UUID)];
            let household = Arc::new(Mutex::new(parse_household_topology(HT_HOUSEHOLD)));
            let mut client =
                StubTopologyClient::new(vec![group(KITCHEN, KITCHEN_UUID)], Arc::clone(&household));
            client.speakers = vec![speaker(KITCHEN, KITCHEN_UUID)];
            let network = NetworkContext::for_test();
            let callback_url = network.gena_callback_url();
            let monitor = create_monitor_with_client(
                client,
                network,
                sonos_state,
                Arc::new(CollectingEmitter::new()),
            );
            let refresh = || async {
                if full {
                    monitor.refresh_topology().await.unwrap();
                } else {
                    monitor.quick_refresh_zone_groups().await.unwrap();
                }
            };
            let service = SonosService::ZoneGroupTopology;
            let held = || monitor.gena_manager.is_subscribed(KITCHEN, service);
            monitor
                .gena_manager
                .insert_for_test(KITCHEN, service, &callback_url);
            refresh().await;
            assert!(held(), "full: {full}");

            let rebooted = with_device_attr(HT_HOUSEHOLD, KITCHEN_UUID, "BootSeq", "58");
            *household.lock().unwrap() = parse_household_topology(&rebooted);
            refresh().await;

            // Nothing answers here, so it cannot be made again.
            assert!(!held(), "full: {full}");
        }
    }

    #[test]
    fn a_satellite_change_concerns_the_primary_that_fetches() {
        use crate::sonos::test_fixtures::{HT_HOUSEHOLD, HT_LR_UUID, HT_PRIMARY_UUID, HT_SUB_UUID};
        use crate::sonos::zone_groups::parse_household_topology;

        let household = parse_household_topology(HT_HOUSEHOLD);
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();

        // The missing satellite is no longer listed: its primary is.
        let missing = MemberChange::SatelliteMissing {
            primary_uuid: HT_PRIMARY_UUID.to_string(),
            uuid: HT_LR_UUID.to_string(),
            role: "LR".to_string(),
        };
        assert_eq!(related_ips(&household, &missing), vec![ip("192.168.2.204")]);

        // A satellite rebooting concerns itself and the primary it plays for.
        let rebooted = MemberChange::DeviceRebooted {
            uuid: HT_SUB_UUID.to_string(),
            from: 31,
            to: 32,
        };
        assert_eq!(
            related_ips(&household, &rebooted),
            vec![ip("192.168.2.205"), ip("192.168.2.204")]
        );
        assert_eq!(
            describe_change(&household, &missing),
            format!(
                "HT {HT_PRIMARY_UUID}(192.168.2.204) Living Room: satellite {HT_LR_UUID} (LR) \
                 missing"
            )
        );
    }

    /// A Windows laptop on a full-tunnel VPN at launch: the client's adapter
    /// has a generic friendly name the virtual-interface filter cannot know,
    /// its private address owns the default route, and the speakers are on the
    /// Wi-Fi LAN.
    fn tunnel_network() -> NetworkContext {
        let detector = Arc::new(crate::context::FakeInterfaceDetector::new(
            &[("Ethernet 2", "10.8.0.2"), ("Wi-Fi", "192.168.2.50")],
            Some("10.8.0.2"),
        ));
        NetworkContext::auto_detect(0, detector).unwrap()
    }

    fn speaker(ip: &str, uuid: &str) -> Speaker {
        Speaker {
            ip: ip.to_string(),
            name: format!("Room {ip}"),
            uuid: uuid.to_string(),
            model_name: Some("One".to_string()),
        }
    }

    #[tokio::test]
    async fn the_first_discovery_moves_the_address_onto_the_speakers_lan_before_subscribing() {
        let network = tunnel_network();
        // Nothing is known at launch, so the default route decides.
        assert_eq!(network.get_local_ip(), "10.8.0.2");

        let mut client = StubTopologyClient::new(
            vec![group("192.168.2.204", "RINCON_A")],
            Arc::new(Mutex::new(HouseholdTopology::default())),
        );
        client.speakers = vec![speaker("192.168.2.204", "RINCON_A")];
        client.network = Some(network.clone());
        let ip_at_soap = Arc::clone(&client.ip_at_soap);
        let monitor = create_monitor_with_client(
            client,
            network.clone(),
            Arc::new(SonosState::default()),
            Arc::new(CollectingEmitter::new()) as Arc<dyn EventEmitter>,
        );

        monitor.refresh_topology().await.unwrap();

        // Corrected in the same refresh, before the groups were published or
        // the first subscription was attempted - not a refresh interval later.
        assert_eq!(ip_at_soap.lock().unwrap().as_deref(), Some("192.168.2.50"));
        assert_eq!(network.get_local_ip(), "192.168.2.50");
        assert_eq!(
            network.gena_callback_url(),
            "http://192.168.2.50:0/sonos/gena"
        );
    }

    #[tokio::test]
    async fn a_refresh_that_discovers_nothing_keeps_the_launch_address() {
        let network = tunnel_network();
        let monitor = create_monitor_with_client(
            StubTopologyClient::new(
                Vec::new(),
                Arc::new(Mutex::new(HouseholdTopology::default())),
            ),
            network.clone(),
            Arc::new(SonosState::default()),
            Arc::new(CollectingEmitter::new()) as Arc<dyn EventEmitter>,
        );

        assert!(monitor.refresh_topology().await.is_err());
        assert_eq!(network.get_local_ip(), "10.8.0.2");
    }

    #[tokio::test]
    async fn a_rejected_subscription_is_retried_on_the_speakers_subnet() {
        // A speaker refused SUBSCRIBE with 412 while we still advertised the
        // tunnel: the retry must carry a callback on the LAN address.
        let network = tunnel_network();
        let monitor = create_monitor_with_client(
            StubTopologyClient::new(
                Vec::new(),
                Arc::new(Mutex::new(HouseholdTopology::default())),
            ),
            network.clone(),
            Arc::new(SonosState::default()),
            Arc::new(CollectingEmitter::new()) as Arc<dyn EventEmitter>,
        );
        let rejected = network.gena_callback_url();

        assert_eq!(
            monitor
                .corrected_callback_after_rejection("192.168.2.204", &rejected)
                .as_deref(),
            Some("http://192.168.2.50:0/sonos/gena")
        );

        // Detection now agrees with the callback, so a second rejection has
        // nothing better to retry with.
        assert_eq!(
            monitor.corrected_callback_after_rejection(
                "192.168.2.204",
                "http://192.168.2.50:0/sonos/gena"
            ),
            None
        );
    }

    #[tokio::test]
    async fn the_headless_server_keeps_its_configured_address() {
        // Explicit mode: a refresh that finds speakers elsewhere changes nothing.
        let network = NetworkContext::explicit(0, "100.96.0.12".parse().unwrap());
        let mut client = StubTopologyClient::new(
            vec![group("192.168.2.204", "RINCON_A")],
            Arc::new(Mutex::new(HouseholdTopology::default())),
        );
        client.speakers = vec![speaker("192.168.2.204", "RINCON_A")];
        let monitor = create_monitor_with_client(
            client,
            network.clone(),
            Arc::new(SonosState::default()),
            Arc::new(CollectingEmitter::new()) as Arc<dyn EventEmitter>,
        );

        monitor.refresh_topology().await.unwrap();
        assert_eq!(network.get_local_ip(), "100.96.0.12");
        assert_eq!(
            monitor.corrected_callback_after_rejection(
                "192.168.2.204",
                "http://100.96.0.12:0/sonos/gena"
            ),
            None
        );
    }

    /// A monitor that discovers one speaker whose zone group reads are
    /// refused while the returned flag is set.
    fn upnp_switchable_monitor(
        emitter: Arc<CollectingEmitter>,
    ) -> (TopologyMonitor, Arc<AtomicBool>) {
        let mut client = StubTopologyClient::new(
            vec![group("192.168.2.204", "RINCON_A")],
            Arc::new(Mutex::new(HouseholdTopology::default())),
        );
        client.speakers = vec![speaker("192.168.2.204", "RINCON_A")];
        let upnp_off = Arc::clone(&client.upnp_off);
        let monitor = create_monitor_with_client(
            client,
            NetworkContext::for_test(),
            Arc::new(SonosState::default()),
            emitter as Arc<dyn EventEmitter>,
        );
        (monitor, upnp_off)
    }

    fn upnp_disabled() -> (NetworkHealth, Option<String>) {
        (
            NetworkHealth::Degraded,
            Some(SPEAKERS_UPNP_DISABLED.to_string()),
        )
    }

    #[tokio::test]
    async fn a_speaker_refusing_control_reports_upnp_switched_off() {
        let emitter = Arc::new(CollectingEmitter::new());
        let (monitor, upnp_off) = upnp_switchable_monitor(Arc::clone(&emitter));
        upnp_off.store(true, Ordering::Relaxed);

        assert!(monitor.refresh_topology().await.is_err());

        let health = monitor.get_network_health();
        assert_eq!((health.health, health.reason), upnp_disabled());
        assert_eq!(emitter.health_changes(), vec![upnp_disabled()]);
    }

    #[tokio::test]
    async fn a_household_found_on_port_1443_is_healthy_and_never_judged_by_events() {
        let emitter = Arc::new(CollectingEmitter::new());
        let (monitor, upnp_off) = upnp_switchable_monitor(Arc::clone(&emitter));
        upnp_off.store(true, Ordering::Relaxed);
        assert!(monitor.refresh_topology().await.is_err());

        // The router answers from port 1443 and moves the route there.
        upnp_off.store(false, Ordering::Relaxed);
        monitor
            .arbiter
            .route()
            .set(crate::sonos::routed::Route::Lan);
        monitor.refresh_topology().await.unwrap();
        // Not the first discovery, groups and no transport state: on UPnP
        // that could read as events not arriving. Over port 1443 it cannot.
        monitor.refresh_topology().await.unwrap();

        let health = monitor.get_network_health();
        assert_eq!((health.health, health.reason), (NetworkHealth::Ok, None));
        assert_eq!(
            emitter.health_changes(),
            vec![upnp_disabled(), (NetworkHealth::Ok, None)]
        );
        assert_eq!(monitor.gena_manager.subscription_count(), 0);
    }

    #[tokio::test]
    async fn a_new_reason_for_the_same_health_is_sent() {
        let emitter = Arc::new(CollectingEmitter::new());
        let (monitor, upnp_off) = upnp_switchable_monitor(Arc::clone(&emitter));
        monitor.set_network_health(
            NetworkHealth::Degraded,
            Some("speakers_unreachable".to_string()),
        );
        upnp_off.store(true, Ordering::Relaxed);

        assert!(monitor.refresh_topology().await.is_err());

        assert_eq!(
            emitter.health_changes(),
            vec![
                (
                    NetworkHealth::Degraded,
                    Some("speakers_unreachable".to_string())
                ),
                upnp_disabled(),
            ]
        );
    }

    #[tokio::test]
    async fn switching_upnp_back_on_clears_the_notice_without_blaming_the_network() {
        let emitter = Arc::new(CollectingEmitter::new());
        let (monitor, upnp_off) = upnp_switchable_monitor(Arc::clone(&emitter));
        upnp_off.store(true, Ordering::Relaxed);
        assert!(monitor.refresh_topology().await.is_err());
        // A second refusal changes nothing, so nothing more is sent.
        assert!(monitor.refresh_topology().await.is_err());

        upnp_off.store(false, Ordering::Relaxed);
        // No speaker has reported a transport state yet; that is no reason to
        // say the speakers are not answering.
        monitor.refresh_topology().await.unwrap();

        let health = monitor.get_network_health();
        assert_eq!((health.health, health.reason), (NetworkHealth::Ok, None));
        assert_eq!(
            emitter.health_changes(),
            vec![upnp_disabled(), (NetworkHealth::Ok, None)]
        );
    }

    #[tokio::test]
    async fn asking_again_after_upnp_is_back_on_clears_the_notice() {
        let emitter = Arc::new(CollectingEmitter::new());
        let (monitor, upnp_off) = upnp_switchable_monitor(Arc::clone(&emitter));
        // The groups are known from before the switch went off.
        monitor.refresh_topology().await.unwrap();
        upnp_off.store(true, Ordering::Relaxed);
        assert!(monitor.refresh_topology().await.is_err());

        upnp_off.store(false, Ordering::Relaxed);
        monitor.quick_refresh_zone_groups().await.unwrap();

        let health = monitor.get_network_health();
        assert_eq!((health.health, health.reason), (NetworkHealth::Ok, None));
    }

    #[tokio::test]
    async fn the_missing_port_is_reported_once_and_until_the_server_has_one() {
        let emitter = Arc::new(CollectingEmitter::new());
        let (monitor, _) = upnp_switchable_monitor(Arc::clone(&emitter));
        let reported = (NetworkHealth::Degraded, Some(SERVER_NO_PORT.to_string()));
        // Every failed try reports it.
        monitor.report_no_port();
        monitor.report_no_port();
        assert_eq!(emitter.health_changes(), vec![reported.clone()]);

        monitor.network.set_port(49400);
        let cleared = async {
            while emitter.health_changes().len() < 2 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::select! {
            () = monitor.monitor() => unreachable!("it never ends by itself"),
            result = tokio::time::timeout(Duration::from_secs(5), cleared) => {
                result.expect("the report is taken back");
            }
        }
        assert_eq!(
            emitter.health_changes()[..2],
            [reported, (NetworkHealth::Ok, None)]
        );
    }
}

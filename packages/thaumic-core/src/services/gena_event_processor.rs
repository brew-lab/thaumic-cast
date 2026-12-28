//! GENA event processing service.
//!
//! Responsibilities:
//! - Processing GENA NOTIFY requests
//! - Updating SonosState based on event types
//! - Broadcasting events to WebSocket clients

use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use tokio::sync::{mpsc, Notify};

use crate::events::{EventEmitter, SonosEvent};
use crate::runtime::TokioSpawner;
use crate::services::stream_coordinator::StreamCoordinator;
use crate::sonos::gena::GenaSubscriptionManager;
use crate::sonos::gena_parser;
use crate::sonos::services::SonosService;
use crate::sonos::types::TransportState;
use crate::state::SonosState;
use crate::stream::uri_for_log;

/// How long after a cast's leader reports STOPPED it is first asked whether it
/// is (see [`GenaEventProcessor::check_stopped`]). Clients act on a STOPPED
/// that holds for 500 ms, so the answer has to be there by then.
const FIRST_STOPPED_CHECK: Duration = Duration::from_millis(250);

/// How long between the checks after that, and how many there are in all: past
/// the 5 s in which clients let a room that has just joined report STOPPED.
const STOPPED_CHECK_EVERY: Duration = Duration::from_secs(1);
const STOPPED_CHECKS: usize = 10;

/// Dependencies required for event processing.
///
/// Extracted to allow sharing between sync and async contexts.
#[derive(Clone)]
struct EventProcessorDeps {
    sonos_state: Arc<SonosState>,
    emitter: Arc<dyn EventEmitter>,
    refresh_notify: Arc<Notify>,
    stream_coordinator: Arc<StreamCoordinator>,
    /// Task spawner for background tasks.
    spawner: TokioSpawner,
}

/// Processes GENA events and updates application state.
pub struct GenaEventProcessor {
    gena_manager: Arc<GenaSubscriptionManager>,
    deps: EventProcessorDeps,
    gena_event_rx: Arc<Mutex<Option<mpsc::Receiver<SonosEvent>>>>,
}

impl GenaEventProcessor {
    /// Creates a new GenaEventProcessor.
    pub fn new(
        gena_manager: Arc<GenaSubscriptionManager>,
        stream_coordinator: Arc<StreamCoordinator>,
        sonos_state: Arc<SonosState>,
        emitter: Arc<dyn EventEmitter>,
        gena_event_rx: mpsc::Receiver<SonosEvent>,
        refresh_notify: Arc<Notify>,
        spawner: TokioSpawner,
    ) -> Self {
        Self {
            gena_manager,
            deps: EventProcessorDeps {
                sonos_state,
                emitter,
                refresh_notify,
                stream_coordinator,
                spawner,
            },
            gena_event_rx: Arc::new(Mutex::new(Some(gena_event_rx))),
        }
    }

    /// Handles a GENA NOTIFY event from an HTTP handler.
    ///
    /// Resolves the subscription, routes to the appropriate parser by service type,
    /// updates internal state, and broadcasts to WebSocket clients.
    pub fn handle_gena_notify(&self, sid: &str, body: &str) -> Vec<SonosEvent> {
        let Some((ip, service)) = self.gena_manager.resolve_sid(sid) else {
            return vec![];
        };

        let events = match service {
            SonosService::AVTransport => {
                let stream_coordinator = Arc::clone(&self.deps.stream_coordinator);
                let get_expected = move |ip: &str| stream_coordinator.get_expected_stream(ip);
                let events = gena_parser::parse_av_transport_events(&ip, body, Some(get_expected));
                Self::screen_source_changes(&self.deps, &ip, events)
            }
            SonosService::GroupRenderingControl => {
                gena_parser::parse_group_rendering_events(&ip, body)
            }
            SonosService::ZoneGroupTopology => gena_parser::parse_zone_topology_events(body),
            SonosService::RenderingControl => {
                let events = gena_parser::parse_rendering_control_events(&ip, body);
                log::info!(
                    "[GENA] RenderingControl NOTIFY from {}: {} event(s)",
                    ip,
                    events.len()
                );
                events
            }
        };

        for event in &events {
            Self::take_event(&self.deps, event);
        }

        events
    }

    /// Drops a source change that is no source change:
    /// - `ip` reporting, late, the stream the companion itself switched it
    ///   away from: acting on it would end the stream the speaker was just
    ///   given;
    /// - the household regrouping the cast's rooms while they keep playing
    ///   it (the room leads its group with the cast's stream now, playing
    ///   rather than stopped as a room is that left the group, or follows
    ///   another room of the cast): the sessions follow the new grouping and
    ///   the cast plays on (see [`StreamCoordinator::follow_regroup`]).
    ///
    /// This runs before any event of the NOTIFY is acted on, so the
    /// transport state it carries is handled with the sessions rewritten.
    /// Everything else in the NOTIFY is kept, and a track report tells the
    /// coordinator when the speaker has caught up with a switch.
    fn screen_source_changes(
        deps: &EventProcessorDeps,
        ip: &str,
        events: Vec<SonosEvent>,
    ) -> Vec<SonosEvent> {
        let coordinator = &deps.stream_coordinator;
        let stopped = events.iter().any(|event| {
            matches!(
                event,
                SonosEvent::TransportState {
                    speaker_ip,
                    state: TransportState::Stopped,
                    ..
                } if speaker_ip == ip
            )
        });
        let mut kept = Vec::with_capacity(events.len());
        for event in events {
            match &event {
                SonosEvent::SourceChanged { current_uri, .. }
                    if coordinator.is_superseded_echo(ip, current_uri)
                        || coordinator.follow_regroup(ip, current_uri, stopped) =>
                {
                    continue;
                }
                SonosEvent::TransportState {
                    current_uri: Some(current_uri),
                    ..
                } => coordinator.note_reported_track(ip, current_uri),
                _ => {}
            }
            kept.push(event);
        }
        kept
    }

    /// Processes an event heard from a speaker and, if it is STOPPED, has the
    /// speaker asked whether it is. With no cast there is nothing to end.
    fn take_event(deps: &EventProcessorDeps, event: &SonosEvent) {
        let mut event = event.clone();
        if let SonosEvent::TransportState {
            speaker_ip,
            state,
            current_uri,
            ..
        } = &mut event
        {
            *state = deps
                .stream_coordinator
                .cast_reads(speaker_ip, *state, current_uri.as_deref());
        }
        let event = &event;
        Self::process_event_with_deps(deps, event);
        if let SonosEvent::TransportState {
            speaker_ip,
            state: TransportState::Stopped,
            ..
        } = event
        {
            if deps.stream_coordinator.stream_count() > 0 {
                deps.spawner
                    .spawn(Self::check_stopped(deps.clone(), speaker_ip.clone()));
            }
        }
    }

    /// Asks a speaker that reported STOPPED whether it is, while it leads a
    /// cast, and reports what it says as GENA would when that differs.
    ///
    /// A speaker can report STOPPED as a cast starts, and the PLAYING after it
    /// can come late: 24 s in one cast on a Play:1 (2026-12-22), which clients
    /// had by then taken for a room that stopped. The next event heard from
    /// the speaker is newer and ends the checks.
    async fn check_stopped(deps: EventProcessorDeps, speaker_ip: String) {
        let heard = || deps.sonos_state.transport_heard_at(&speaker_ip);
        let mut last_heard = heard();
        let mut recorded = TransportState::Stopped;
        let mut wait = FIRST_STOPPED_CHECK;
        for _ in 0..STOPPED_CHECKS {
            tokio::time::sleep(wait).await;
            wait = STOPPED_CHECK_EVERY;
            if heard() != last_heard || deps.stream_coordinator.stream_count() == 0 {
                return;
            }
            // None too while a starting cast has no session yet: look again.
            let read = deps
                .stream_coordinator
                .read_leader_transport(&speaker_ip)
                .await;
            if heard() != last_heard {
                return;
            }
            let Some(state) = read.filter(|state| *state != recorded) else {
                continue;
            };
            log::info!(
                "[GenaEventProcessor] {speaker_ip} reads {state:?}, not the {recorded:?} heard \
                 last; reporting it"
            );
            Self::process_event_with_deps(
                &deps,
                &SonosEvent::transport_read(speaker_ip.clone(), state),
            );
            if matches!(state, TransportState::Playing | TransportState::Paused) {
                return;
            }
            recorded = state;
            last_heard = heard();
        }
    }

    /// Core event processing logic shared between sync and async contexts.
    ///
    /// A transport state that is only a speaker switching from one PCM
    /// segment of a cast to the next is recorded and acted on like any other,
    /// but not broadcast (see `SonosState::screen_transport`). Nor is a
    /// change of the groups, which clients get from the refresh it asks for.
    fn process_event_with_deps(deps: &EventProcessorDeps, event: &SonosEvent) {
        let mut broadcast = true;
        match event {
            SonosEvent::TransportState {
                speaker_ip,
                state: transport_state,
                current_uri,
                next_uri,
                ..
            } => {
                deps.sonos_state
                    .record_transport_state(speaker_ip, *transport_state);
                deps.stream_coordinator.note_transport_state(
                    speaker_ip,
                    *transport_state,
                    current_uri.as_deref(),
                    next_uri.as_deref(),
                );
                broadcast = deps
                    .sonos_state
                    .screen_transport(speaker_ip, *transport_state);
                log::info!(
                    "[GenaEventProcessor] Transport state: {} -> {:?}{}",
                    speaker_ip,
                    transport_state,
                    if broadcast {
                        ""
                    } else {
                        " (held back: switching segments, cut off, or promoted)"
                    }
                );
            }
            SonosEvent::GroupVolume {
                speaker_ip,
                volume,
                fixed,
                ..
            } => {
                log::info!(
                    "[GenaEventProcessor] Group volume change: {} -> {} (fixed: {:?})",
                    speaker_ip,
                    volume,
                    fixed
                );
                deps.sonos_state
                    .group_volumes
                    .insert(speaker_ip.clone(), *volume);
                if let Some(is_fixed) = fixed {
                    deps.sonos_state
                        .group_volume_fixed
                        .insert(speaker_ip.clone(), *is_fixed);
                }
            }
            SonosEvent::GroupMute {
                speaker_ip, muted, ..
            } => {
                log::info!(
                    "[GenaEventProcessor] Group mute change: {} -> {}",
                    speaker_ip,
                    muted
                );
                deps.sonos_state
                    .group_mutes
                    .insert(speaker_ip.clone(), *muted);
            }
            SonosEvent::ZoneGroupsUpdated { groups, .. } => {
                // GENA notification bodies can carry stale topology data
                // (e.g., still showing combined groups after an unjoin).
                // Instead of directly overwriting state with potentially stale
                // data, signal the topology monitor to do a fresh SOAP fetch.
                // Clients get the groups from that, for the same reason.
                broadcast = false;
                log::info!(
                    "[GenaEventProcessor] Zone groups changed ({} groups), requesting topology refresh",
                    groups.len()
                );
                deps.refresh_notify.notify_one();
            }
            SonosEvent::SourceChanged {
                speaker_ip,
                current_uri,
                expected_uri,
                ..
            } => {
                log::warn!(
                    "[GenaEventProcessor] Source changed on {}: current={}, expected={:?}",
                    speaker_ip,
                    uri_for_log(current_uri),
                    expected_uri
                );
                // Clean up playback session - speaker is no longer playing our stream
                deps.stream_coordinator
                    .handle_source_changed(speaker_ip, current_uri);
            }
            SonosEvent::SubscriptionLost {
                speaker_ip,
                service,
                reason,
            } => {
                log::error!(
                    "[GenaEventProcessor] Subscription lost for {:?} on {}: {}",
                    service,
                    speaker_ip,
                    reason
                );
                // Trigger a topology refresh to attempt recovery
                deps.refresh_notify.notify_one();
            }
        }

        // Emit event to listeners
        if broadcast {
            deps.emitter.emit_sonos(event.clone());
        }
    }

    /// Spawns a task to forward internal GENA events (e.g., SubscriptionLost) to WebSocket clients.
    ///
    /// This handles events emitted internally by `GenaSubscriptionManager` (via its mpsc channel),
    /// as opposed to events from HTTP NOTIFY which go through `handle_gena_notify()`.
    ///
    /// Both paths apply the same processing: state updates + broadcast to clients.
    pub fn start_event_forwarder(&self) {
        let deps = self.deps.clone();
        let gena_event_rx = self.gena_event_rx.clone();

        self.deps.spawner.spawn(async move {
            let rx = gena_event_rx.lock().take();
            if let Some(mut rx) = rx {
                while let Some(event) = rx.recv().await {
                    // Port 1443 reports a speaker's track and source here.
                    let ip = match &event {
                        SonosEvent::SourceChanged { speaker_ip, .. }
                        | SonosEvent::TransportState { speaker_ip, .. } => speaker_ip.clone(),
                        _ => String::new(),
                    };
                    for event in &Self::screen_source_changes(&deps, &ip, vec![event]) {
                        if let SonosEvent::SourceChanged { current_uri, .. } = event {
                            deps.stream_coordinator.settle_moved_cast(&ip, current_uri);
                        }
                        Self::take_event(&deps, event);
                    }
                }
            }
        });
    }
}

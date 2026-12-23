//! Application services layer.
//!
//! This module contains the business logic services that orchestrate
//! between the API layer and infrastructure (sonos/, stream/).

pub mod discovery_service;
pub mod gena_event_processor;
pub mod manual_speakers;
pub mod playback_session_store;
pub(crate) mod regroup;
pub mod speaker_monitor;
pub(crate) mod start_volume;
pub mod stream_coordinator;
pub(crate) mod sync_group_manager;
pub mod topology_monitor;
pub(crate) mod volume_router;

pub use discovery_service::DiscoveryService;
pub use playback_session_store::{GroupRole, PlaybackResult, PlaybackSession};
pub use speaker_monitor::control::{drift_compensation_mode, DriftMode, DRIFT_COMPENSATION_ENV};
pub use speaker_monitor::monitor::{
    parse_speaker_monitor_switch, SpeakerMonitor, SPEAKER_DIAGNOSTICS_ENV, SPEAKER_MONITOR_ENV,
};
pub use stream_coordinator::{CaptureStreamError, CaptureStreamSession, StreamCoordinator};
pub use topology_monitor::{TopologyMonitor, TopologyMonitorConfig};

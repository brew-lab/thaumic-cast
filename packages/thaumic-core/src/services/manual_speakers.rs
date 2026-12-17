//! Speakers added by hand, for a network where discovery does not find them.

use std::path::Path;

use reqwest::Client;
use thiserror::Error;

use crate::error::ErrorCode;
use crate::sonos::discovery::{probe_speaker_by_ip, DiscoveryError};
use crate::state::ManualSpeakerConfig;
use crate::utils::{parse_speaker_ip, IpValidationError};

/// Why a speaker could not be added by its address.
#[derive(Debug, Error)]
pub enum AddSpeakerError {
    /// What was typed is not an address a Sonos speaker can have.
    #[error(transparent)]
    Address(#[from] IpValidationError),

    /// No Sonos speaker answered there.
    #[error(transparent)]
    Probe(#[from] DiscoveryError),

    /// The list could not be written.
    #[error("Could not keep the address: {0}")]
    Save(#[from] std::io::Error),
}

impl ErrorCode for AddSpeakerError {
    fn code(&self) -> &'static str {
        match self {
            Self::Address(e) => e.code(),
            Self::Probe(e) => e.code(),
            Self::Save(_) => "save_failed",
        }
    }
}

/// Keeps the speaker at the address `typed` in `data_dir`, once a Sonos speaker
/// answers there. `typed` may be anything [`parse_speaker_ip`] reads.
///
/// The caller then has the topology refreshed, so the speaker is found. It
/// takes the client rather than a service, so a caller that may outlast the
/// services holds none of them while the speaker is asked.
///
/// # Errors
///
/// Fails if `typed` is not a speaker's address, no Sonos speaker answers there,
/// or the list cannot be written.
pub async fn add_manual_speaker(
    client: &Client,
    data_dir: &Path,
    typed: &str,
) -> Result<(), AddSpeakerError> {
    let ip = parse_speaker_ip(typed)?.to_string();
    probe_speaker_by_ip(client, &ip).await?;
    ManualSpeakerConfig::add_ip_atomic(data_dir, ip)?;
    Ok(())
}

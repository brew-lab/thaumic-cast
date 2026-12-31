//! The commands that cast apps of this computer, and those for the level of
//! a room.
//!
//! For the app's own window only. No HTTP or WebSocket handler may reach them:
//! whoever chooses an app here can listen to it.

use std::sync::Arc;

use tauri::State;
use thaumic_core::app_cast::{
    AppCastError, AppCastRequest, AppCastStarted, AppCasts, AppCastsState, CastRoom,
    StartVolumeRequest,
};
use thaumic_core::services::PlaybackResult;
use thaumic_core::{CastableApp, RoomVolume};

use crate::api::AppState;
use crate::error::CommandError;

impl AppState {
    /// This computer's casts, or the refusal where apps cannot be captured.
    fn casts(&self) -> Result<&Arc<AppCasts>, AppCastError> {
        self.app_casts().ok_or(AppCastError::NotSupported)
    }
}

/// Lists the apps that can be cast, by name.
#[tauri::command]
pub async fn list_castable_apps(
    state: State<'_, AppState>,
) -> Result<Vec<CastableApp>, CommandError> {
    Ok(state.casts()?.list().await?)
}

/// Returns everything there is to know of this computer's casts, as the event
/// `app-casts-changed` sends it.
#[tauri::command]
pub fn get_app_casts(state: State<'_, AppState>) -> Result<AppCastsState, CommandError> {
    Ok(state.casts()?.watch().borrow().clone())
}

/// Casts an app of the last list to `rooms`. Answers once every room has been
/// tried, also when none took it.
#[tauri::command]
pub async fn start_app_cast(
    app_id: String,
    rooms: Vec<CastRoom>,
    start_volume: Option<StartVolumeRequest>,
    low_delay: bool,
    state: State<'_, AppState>,
) -> Result<AppCastStarted, CommandError> {
    let request = AppCastRequest {
        app_id,
        rooms,
        start_volume,
        artwork_url: state.artwork_metadata_url(),
        low_delay,
    };
    Ok(state.casts()?.start(request).await?)
}

/// Stops a cast, one that is starting too. Answers once it has gone.
#[tauri::command]
pub async fn stop_app_cast(
    cast_id: String,
    state: State<'_, AppState>,
) -> Result<(), CommandError> {
    state.casts()?.stop(&cast_id).await;
    Ok(())
}

/// Adds rooms to a cast. Name only rooms that are not in it.
#[tauri::command]
pub async fn add_app_cast_rooms(
    cast_id: String,
    rooms: Vec<CastRoom>,
    start_volume: Option<StartVolumeRequest>,
    state: State<'_, AppState>,
) -> Result<Vec<PlaybackResult>, CommandError> {
    let artwork_url = state.artwork_metadata_url();
    Ok(state
        .casts()?
        .add_rooms(&cast_id, &rooms, start_volume.as_ref(), &artwork_url)
        .await?)
}

/// Takes a room out of a cast. The last one is a stop.
#[tauri::command]
pub async fn remove_app_cast_room(
    cast_id: String,
    speaker_ip: String,
    state: State<'_, AppState>,
) -> Result<(), CommandError> {
    Ok(state.casts()?.remove_room(&cast_id, &speaker_ip).await?)
}

/// Sets whether this computer is muted while its apps are cast. A refusal by
/// the system shows in the state.
#[tauri::command]
pub async fn set_app_cast_mute(
    muted: bool,
    state: State<'_, AppState>,
) -> Result<(), CommandError> {
    state.casts()?.set_mute(muted).await;
    Ok(())
}

/// Returns the level of a room.
#[tauri::command]
pub async fn get_room_volume(
    speaker_ip: String,
    state: State<'_, AppState>,
) -> Result<RoomVolume, CommandError> {
    Ok(state.services.room_volume(&speaker_ip).await?)
}

/// Sets the level of a room, or with `group` of the whole cast it plays in.
#[tauri::command]
pub async fn set_room_volume(
    speaker_ip: String,
    volume: u8,
    group: bool,
    state: State<'_, AppState>,
) -> Result<(), CommandError> {
    let services = &state.services;
    Ok(services.set_room_volume(&speaker_ip, volume, group).await?)
}

/// Mutes or unmutes a room, or with `group` the whole cast it plays in.
#[tauri::command]
pub async fn set_room_mute(
    speaker_ip: String,
    muted: bool,
    group: bool,
    state: State<'_, AppState>,
) -> Result<(), CommandError> {
    let services = &state.services;
    Ok(services.set_room_mute(&speaker_ip, muted, group).await?)
}

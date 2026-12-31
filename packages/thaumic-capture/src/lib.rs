//! Platform-specific audio capture for Thaumic Cast.
//!
//! On Windows: the capture of one process with WASAPI loopback, the browser to
//! capture for the extension, and for the desktop app's own casts the running
//! apps and this computer's mute ([`this_computer`]). On macOS and Linux the
//! same for the desktop app alone.
//! `wasapi_available()` returns `false` everywhere but on Windows.

use std::path::Path;
use std::sync::Arc;

#[cfg(target_os = "linux")]
use thaumic_core::capture::CaptureError;
use thaumic_core::capture::{AppAudio, OutputMute};

// The rules of both are plain Rust, so that they are tested on any system.
#[cfg(any(windows, target_os = "macos", target_os = "linux", test))]
mod apps;
#[cfg(any(windows, target_os = "linux", test))]
mod mute;
#[cfg(any(windows, test))]
mod packet_times;
#[cfg(windows)]
mod pid;
#[cfg(windows)]
mod process;
#[cfg(target_os = "linux")]
mod pulse;
// Built everywhere, so that it stays right for the systems it is for.
#[cfg_attr(
    not(any(target_os = "macos", target_os = "linux", test)),
    expect(dead_code, reason = "Windows delivers its sound in packets")
)]
mod steady;
#[cfg(any(target_os = "macos", test))]
mod tap;
#[cfg(any(windows, target_os = "macos", target_os = "linux", test))]
mod thread;
#[cfg(windows)]
mod wasapi;

#[cfg(windows)]
pub use pid::find_browser_pid;
#[cfg(windows)]
pub use wasapi::WasapiSource;

/// What casting this computer's apps needs of it.
pub struct ThisComputer {
    /// The running apps.
    pub apps: Arc<dyn AppAudio>,
    /// The mute of its audio output.
    pub output: Arc<dyn OutputMute>,
}

/// Calls `offer` once this computer's apps can be cast: before it returns,
/// later and on another thread, or never. First undoes a mute that an earlier
/// run of the app left behind, which is recorded in `app_data_dir`.
///
/// Call it once, and keep what is offered from anything that answers the
/// network: it can name any app.
pub fn this_computer(app_data_dir: &Path, offer: impl FnOnce(ThisComputer) + Send + 'static) {
    #[cfg(windows)]
    if wasapi_available() {
        match mute::start(app_data_dir) {
            Ok(output) => offer(ThisComputer {
                apps: Arc::new(apps::RunningApps::default()),
                output: Arc::new(output),
            }),
            Err(e) => log::error!("This computer's apps cannot be cast: {e}"),
        }
    }
    // Until the app is signed with a certificate, macOS may ask for the
    // permission to hear other apps again after an update.
    #[cfg(target_os = "macos")]
    if let Some(mac) = this_mac() {
        offer(mac);
    }
    #[cfg(target_os = "linux")]
    if let Err(e) = offer_when_there_is_sound(None, app_data_dir, offer) {
        log::error!("This computer's apps cannot be cast: {e}");
    }
    // A Mac's mute ends with the app, and leaves nothing to undo.
    #[cfg(not(any(windows, target_os = "linux")))]
    let _ = app_data_dir;
    #[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
    let _ = offer;
}

/// This Mac, if it can tap apps. Asks the user for nothing: the first cast
/// does.
#[cfg(target_os = "macos")]
fn this_mac() -> Option<ThisComputer> {
    let wish = tap::Wish::default();
    tap::is_available().then(|| ThisComputer {
        apps: Arc::new(apps::RunningApps::new(wish.clone())),
        output: Arc::new(wish),
    })
}

/// Calls `offer` once the sound server at `address` answers, or the user's own if
/// that is `None`: it may start after the app. Returns at once.
///
/// # Errors
///
/// When there is no thread to wait on.
#[cfg(target_os = "linux")]
fn offer_when_there_is_sound(
    address: Option<String>,
    app_data_dir: &Path,
    offer: impl FnOnce(ThisComputer) + Send + 'static,
) -> Result<(), CaptureError> {
    let (answered, answer) = std::sync::mpsc::channel();
    let output = Arc::new(mute::start(app_data_dir, address.clone(), answered)?);
    std::thread::Builder::new()
        .name("computer-offer".into())
        .spawn(move || {
            // The mute's thread says why if it ends without an answer.
            if answer.recv().is_err() {
                return;
            }
            let apps = Arc::new(apps::RunningApps::new(address));
            offer(ThisComputer { apps, output });
        })
        .map_err(|e| CaptureError::ThreadSpawn(e.to_string()))?;
    Ok(())
}

/// Runtime check for WASAPI process loopback availability.
///
/// Checks that the Windows build number is at least 20348, Microsoft's documented
/// minimum for `AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`. That is Windows
/// Server 2022, so in practice Windows 11 (22000 and up): no Windows 10 release
/// reaches it, whatever the docs' "Windows 10 Build 20348" suggests. The build is read
/// in-process with `RtlGetVersion`, which manifests cannot make lie, rather than
/// by starting a program: a console program started from the desktop app
/// flashes a window, and this is asked on every `/health` request.
/// Always returns `false` on non-Windows platforms.
pub fn wasapi_available() -> bool {
    #[cfg(windows)]
    {
        windows_version::OsVersion::current().build >= 20348
    }
    #[cfg(not(windows))]
    {
        false
    }
}

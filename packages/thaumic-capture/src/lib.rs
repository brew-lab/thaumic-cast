//! Platform-specific audio capture for Thaumic Cast.
//!
//! On Windows: the capture of one process with WASAPI loopback, the browser to
//! capture for the extension, and for the desktop app's own casts the running
//! apps and this computer's mute ([`this_computer`]). Elsewhere there is
//! nothing of it yet: `wasapi_available()` returns `false`.

use std::path::Path;
use std::sync::Arc;

use thaumic_core::capture::{AppAudio, OutputMute};

// The rules of both are plain Rust, so that they are tested on any system.
#[cfg(any(windows, test))]
mod apps;
#[cfg(any(windows, test))]
mod mute;
#[cfg(windows)]
mod pid;
#[cfg(windows)]
mod process;
// Built everywhere, so that it stays right for the systems it is for. The first
// of them to use it makes the compiler ask for this line to go.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "for the captures of Linux and macOS, not there yet"
    )
)]
mod steady;
#[cfg(any(windows, test))]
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
    if !wasapi_available() {
        return;
    }
    #[cfg(windows)]
    match mute::start(app_data_dir) {
        Ok(output) => offer(ThisComputer {
            apps: Arc::new(apps::RunningApps::default()),
            output: Arc::new(output),
        }),
        Err(e) => log::error!("This computer's apps cannot be cast: {e}"),
    }
    #[cfg(not(windows))]
    let _ = (app_data_dir, offer);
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

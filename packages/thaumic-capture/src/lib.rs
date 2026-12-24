//! Platform-specific audio capture for Thaumic Cast.
//!
//! On Windows: the capture of one process with WASAPI loopback, the browser to
//! capture for the extension, and for the desktop app's own casts the running
//! apps and this computer's mute ([`this_computer`]). On macOS the same for the
//! desktop app alone, which nothing offers yet. On Linux there is nothing of it
//! yet. `wasapi_available()` returns `false` everywhere but on Windows.

use std::path::Path;
use std::sync::Arc;

use thaumic_core::capture::{AppAudio, OutputMute};

// The rules of both are plain Rust, so that they are tested on any system.
#[cfg(any(windows, target_os = "macos", test))]
#[cfg_attr(
    all(target_os = "macos", not(test)),
    expect(dead_code, reason = "not offered yet, see `this_computer`")
)]
mod apps;
#[cfg(any(windows, test))]
mod mute;
#[cfg(windows)]
mod pid;
#[cfg(windows)]
mod process;
// Built everywhere, so that it stays right for the systems it is for.
#[cfg_attr(
    not(any(target_os = "macos", test)),
    expect(dead_code, reason = "for the capture of Linux, not there yet")
)]
mod steady;
#[cfg(any(target_os = "macos", test))]
#[cfg_attr(
    all(target_os = "macos", not(test)),
    expect(dead_code, reason = "not offered yet, see `this_computer`")
)]
mod tap;
#[cfg(any(windows, target_os = "macos", test))]
#[cfg_attr(
    all(target_os = "macos", not(test)),
    expect(dead_code, reason = "not offered yet, see `this_computer`")
)]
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
    // On macOS this is to offer `this_mac()`, but only from an app that is
    // signed with a certificate, or each update would lose the permission to
    // hear other apps, and after a check by hand on a Mac.
    #[cfg(not(windows))]
    let _ = (app_data_dir, offer);
}

/// This Mac, if it can tap apps. Asks the user for nothing: the first cast
/// does.
#[cfg(target_os = "macos")]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "not offered yet, see `this_computer`")
)]
fn this_mac() -> Option<ThisComputer> {
    let wish = tap::Wish::default();
    tap::is_available().then(|| ThisComputer {
        apps: Arc::new(apps::RunningApps::new(wish.clone())),
        output: Arc::new(wish),
    })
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

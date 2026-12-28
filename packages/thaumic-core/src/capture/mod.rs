//! Audio capture abstractions for platform-specific audio sources.
//!
//! This module defines the [`AudioSource`] and [`AudioSink`] traits used by
//! platform-specific capture implementations (e.g., WASAPI process loopback).
//! Sources push Float32 interleaved audio to sinks, which can bridge into
//! the streaming pipeline or collect samples for diagnostics.

pub(crate) mod diagnostics;

use std::sync::Arc;

use serde::Serialize;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::stream::AudioFormat;

/// Trait for audio capture sources that push frames into the streaming pipeline.
///
/// Each source instance is single-use: after `start()` + `stop()`,
/// create a new instance for the next capture session.
pub trait AudioSource: Send + Sync {
    /// Start capturing. Returns a handle for monitoring errors and stopping.
    ///
    /// The source spawns a dedicated capture thread and pushes audio to the sink.
    /// Returns `CaptureError::AlreadyStarted` if called while a previous capture
    /// session is still active.
    ///
    /// Blocking, for as long as the system asks the user for permission.
    fn start(&self, sink: Arc<dyn AudioSink>) -> Result<CaptureHandle, CaptureError>;

    /// Human-readable name for logging/UI: how the sound is captured, never
    /// the app it is captured from, which the log does not name.
    fn name(&self) -> &str;

    /// Audio format this source produces.
    ///
    /// Once `start()` has returned this MUST report the format actually
    /// negotiated with the platform (sample rate and channel count): the
    /// stream coordinator derives the wire format of the outgoing stream from
    /// it, so a placeholder value here produces a stream header that does not
    /// match the pushed audio. Before `start()` it may return a preferred
    /// format.
    ///
    /// Note: the source delivers Float32 samples via `AudioSink::push_audio`.
    /// The bridge layer handles conversion to the pipeline's PCM16 format.
    fn format(&self) -> AudioFormat;
}

/// Receives Float32 interleaved audio frames from a capture source.
pub trait AudioSink: Send + Sync {
    /// Called by the source on each captured audio buffer.
    ///
    /// `data` is Float32 interleaved samples (e.g., `[L, R, L, R, ...]`).
    /// `frames` is the number of audio frames (samples / channels).
    /// `channels` is the channel count (typically 2).
    /// `flags` contains platform-specific buffer status (discontinuity, silence).
    fn push_audio(&self, data: &[f32], frames: u32, channels: u16, flags: BufferFlags);
}

/// Platform-agnostic buffer status flags passed with each audio callback.
#[derive(Debug, Clone, Copy, Default)]
pub struct BufferFlags {
    /// A gap was detected in the audio stream (e.g., WASAPI `DATA_DISCONTINUITY`).
    pub discontinuity: bool,
    /// The buffer contains silence (e.g., WASAPI `AUDCLNT_BUFFERFLAGS_SILENT`).
    pub silent: bool,
    /// Audio frames the platform discarded between the previous buffer and
    /// this one (from the device position on WASAPI). Sinks backfill this
    /// much silence so downstream timing is not shortened by the loss.
    pub lost_frames: u32,
}

/// Returned by `AudioSource::start()` — owns the capture lifetime.
///
/// Dropping the handle cancels the capture (via `CancellationToken`).
/// Call `stop_and_wait()` for graceful shutdown with cleanup confirmation.
pub struct CaptureHandle {
    /// Receive async errors (disconnections, device changes, process exit, etc.).
    /// Can be `.take()`'d to move the receiver into a monitoring task/select branch.
    pub errors: Option<tokio::sync::mpsc::Receiver<CaptureError>>,
    cancel: CancellationToken,
    join_handle: Option<std::thread::JoinHandle<()>>,
}

impl CaptureHandle {
    /// Create a new `CaptureHandle`.
    pub fn new(
        errors: tokio::sync::mpsc::Receiver<CaptureError>,
        cancel: CancellationToken,
        join_handle: std::thread::JoinHandle<()>,
    ) -> Self {
        Self {
            errors: Some(errors),
            cancel,
            join_handle: Some(join_handle),
        }
    }

    /// Signal capture to stop and wait for the thread to finish cleanup.
    pub fn stop_and_wait(mut self) {
        self.cancel.cancel();
        if let Some(handle) = self.join_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for CaptureHandle {
    fn drop(&mut self) {
        self.cancel.cancel();
        // Don't join in drop — could block unexpectedly.
        // Thread will see cancellation and exit on its own.
    }
}

/// Errors that can occur during audio capture.
#[derive(Debug, Clone, thiserror::Error)]
pub enum CaptureError {
    /// Capture has already been started on this source instance.
    #[error("Capture already started")]
    AlreadyStarted,

    /// Audio device was disconnected or changed during capture.
    #[error("Audio device disconnected or changed")]
    DeviceDisconnected,

    /// The target process exited during capture.
    #[error("Target process exited")]
    ProcessExited,

    /// The client did not name the browser to capture.
    #[error("The extension did not say which browser to capture. It may need updating.")]
    BrowserUnnamed,

    /// The program to capture is not one of [`CAPTURABLE_BROWSERS`].
    #[error("Only Chrome, Edge and Brave can be captured, not '{0}'")]
    BrowserUnsupported(String),

    /// The browser to capture is not running.
    #[error("'{0}' is not running, so it cannot be captured")]
    BrowserNotRunning(&'static str),

    /// The system refuses to let this app at the one to capture.
    #[error(
        "The system does not allow this app to be captured. It may be running as administrator."
    )]
    AccessDenied,

    /// The system has not let us capture any app: the user refused it, or has
    /// not answered.
    #[error("The system has not allowed the sound of other apps to be captured")]
    NotPermitted,

    /// The running copy of the app to capture is no longer there.
    #[error("The app has closed")]
    AppGone,

    /// Platform-specific error.
    #[error("Platform error: {0}")]
    Platform(String),

    /// The audio format is not supported.
    #[error("Unsupported audio format")]
    UnsupportedFormat,

    /// Failed to spawn the capture thread.
    #[error("Thread spawn failed: {0}")]
    ThreadSpawn(String),
}

/// The browsers browser-wide capture may record, by executable name. Others have not been tried
/// with process loopback. The extension's `BrowserExecutable` names the same ones.
pub const CAPTURABLE_BROWSERS: [&str; 3] = ["chrome.exe", "brave.exe", "msedge.exe"];

/// The browser of [`CAPTURABLE_BROWSERS`] a client named as `name`, in any case.
///
/// # Errors
///
/// [`CaptureError::BrowserUnsupported`] for any other program, and [`CaptureError::BrowserUnnamed`]
/// when none was named: guessing could record a browser the user did not choose.
pub fn capturable_browser(name: Option<&str>) -> Result<&'static str, CaptureError> {
    let name = name.ok_or(CaptureError::BrowserUnnamed)?;
    CAPTURABLE_BROWSERS
        .into_iter()
        .find(|browser| browser.eq_ignore_ascii_case(name))
        .ok_or_else(|| CaptureError::BrowserUnsupported(name.to_owned()))
}

/// Factory trait for creating browser capture sources.
///
/// Implemented by the desktop app using `thaumic-capture` to avoid a cyclic
/// dependency between `thaumic-core` and `thaumic-capture`. The factory is
/// stored in `AppState` and called by the WebSocket handler when
/// `START_BROWSER_CAPTURE` is received.
pub trait CaptureSourceFactory: Send + Sync {
    /// Check whether browser capture is available on this platform.
    fn available(&self) -> bool;

    /// Create a capture source for `browser`, one of [`CAPTURABLE_BROWSERS`].
    ///
    /// # Errors
    ///
    /// [`CaptureError::BrowserNotRunning`] when it is not running. Never captures another instead.
    fn create_source(&self, browser: &'static str) -> Result<Arc<dyn AudioSource>, CaptureError>;
}

/// A running app whose sound can be cast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CastableApp {
    /// This running copy of the app. Opaque, and not to be stored.
    pub id: String,
    /// The same the next time the app runs, for "the last app".
    pub remember_key: String,
    /// What to call it.
    pub name: String,
    /// The title of its window, only when two share a name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_title: Option<String>,
    /// A PNG data URL. Not in the list the window is sent every 2 s: a cast
    /// tells its app's.
    #[serde(skip)]
    pub icon: Option<String>,
    /// The system refuses to have it captured, usually because it runs as
    /// administrator.
    pub blocked: bool,
}

/// The apps whose sound can be cast.
///
/// Unlike [`CaptureSourceFactory`] this can name any app, so it is given to
/// [`crate::app_cast::AppCasts`] alone, which no HTTP or WebSocket handler can
/// reach.
pub trait AppAudio: Send + Sync {
    /// The apps that can be cast now. Blocking.
    ///
    /// # Errors
    ///
    /// When the system cannot be asked. No app at all is an empty list.
    fn list(&self) -> Result<Vec<CastableApp>, CaptureError>;

    /// Pins exactly the process `id` named when it was listed. Blocking, for as
    /// long as the system asks the user for permission.
    ///
    /// # Errors
    ///
    /// [`CaptureError::AppGone`] when that copy is no longer running,
    /// [`CaptureError::AccessDenied`] when the system refuses it, and
    /// [`CaptureError::NotPermitted`] when it refuses every app, which
    /// [`AudioSource::start`] may find out instead. Never opens another.
    fn open(&self, id: &str) -> Result<Arc<dyn AudioSource>, CaptureError>;
}

/// How the mute asked of an [`OutputMute`] stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum MuteStanding {
    /// None is asked for.
    #[default]
    Off,
    /// What it mutes is kept muted, also on another output.
    Kept,
    /// Someone else unmuted the output, which ended it.
    Unmuted,
    /// The system would not mute it any longer, which ended it.
    Refused,
    /// It was to be undone, and the output in use is still muted by us.
    StillMuted,
}

/// The mute of this computer while its apps are cast: of its whole output, or,
/// where the system can, of just those apps.
pub trait OutputMute: Send + Sync {
    /// Mutes, and goes on doing so on a new output, or undoes what is still ours
    /// of that: what someone else muted stays muted. Does
    /// nothing once `period` is cancelled. Blocking, for two seconds at most;
    /// [`Self::standing`] shows the result before it returns.
    ///
    /// # Errors
    ///
    /// When the system refuses, or takes longer. A mute that failed is not
    /// carried out later.
    fn set(&self, muted: bool, period: &CancellationToken) -> Result<(), CaptureError>;

    /// Undoes what is still ours, as [`Self::set`] does. Only posts the
    /// request, and is harmless to repeat.
    fn put_back(&self);

    /// Waits until all that was asked for before is done, and would outlast the
    /// computer's end. Blocking, for three seconds at most.
    ///
    /// # Errors
    ///
    /// When it is not done by then.
    fn settle(&self) -> Result<(), CaptureError>;

    /// How the mute stands. What ended it stays until the next is asked for.
    fn standing(&self) -> watch::Receiver<MuteStanding>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_supported_browser_is_capturable_in_any_case() {
        for browser in CAPTURABLE_BROWSERS {
            assert_eq!(capturable_browser(Some(browser)).unwrap(), browser);
            assert_eq!(
                capturable_browser(Some(&browser.to_uppercase())).unwrap(),
                browser
            );
        }
    }

    #[test]
    fn another_program_is_refused() {
        for name in ["spotify.exe", "chrome", "chrome.exe ", ""] {
            assert!(
                matches!(
                    capturable_browser(Some(name)),
                    Err(CaptureError::BrowserUnsupported(asked)) if asked == name
                ),
                "{name:?}"
            );
        }
    }

    #[test]
    fn no_name_is_refused() {
        assert!(matches!(
            capturable_browser(None),
            Err(CaptureError::BrowserUnnamed)
        ));
    }
}

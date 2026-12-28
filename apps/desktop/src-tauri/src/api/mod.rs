//! HTTP/WebSocket API layer for the desktop app.
//!
//! This module provides the desktop-specific state wrapper and delegates
//! HTTP handling to thaumic-core.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::RwLock;
use tauri::{AppHandle, Emitter, Manager};
use thaumic_capture::ThisComputer;
use thaumic_core::app_cast::AppCasts;
use thaumic_core::{
    bootstrap_services, AppInfo, AppState as CoreAppState, AppType, ArtworkConfig, ArtworkSource,
    BootstrappedServices, CompanionSettings, Config, SettingNames, SpeakerEnv, StopAllOutcome,
};
#[cfg(windows)]
use thaumic_core::{AudioSource, CaptureError, CaptureSourceFactory};

use offered_casts::OfferedCasts;

use crate::settings::DesktopSettings;
use crate::tauri_emitter::TauriEventEmitter;

pub mod app_casts;
pub mod commands;
mod offered_casts;

// ─────────────────────────────────────────────────────────────────────────────
// CaptureSourceFactory implementation (Windows only)
// ─────────────────────────────────────────────────────────────────────────────

/// Factory that creates WASAPI process-loopback capture sources.
///
/// Delegates to `thaumic_capture` for PID discovery and `WasapiSource` creation.
/// This lives in the desktop app to avoid a cyclic dependency between
/// `thaumic-core` and `thaumic-capture`.
#[cfg(windows)]
struct WasapiCaptureFactory;

#[cfg(windows)]
impl CaptureSourceFactory for WasapiCaptureFactory {
    fn available(&self) -> bool {
        thaumic_capture::wasapi_available()
    }

    fn create_source(&self, browser: &'static str) -> Result<Arc<dyn AudioSource>, CaptureError> {
        let pid = thaumic_capture::find_browser_pid(browser)?;
        log::info!("[Capture] Capturing {browser} (PID {pid})");
        Ok(Arc::new(thaumic_capture::WasapiSource::open(pid)?))
    }
}

/// Desktop-specific application state.
///
/// Wraps thaumic-core's services and adds Tauri-specific functionality:
/// - TauriEventEmitter for frontend events
/// - AppHandle for restart and app data directory
/// - Lifecycle operations (shutdown, restart)
#[derive(Clone)]
pub struct AppState {
    /// All bootstrapped services from thaumic-core.
    pub services: BootstrappedServices,
    /// Application configuration.
    pub config: Arc<RwLock<Config>>,
    /// What the environment said about the speaker settings when the app
    /// started. Read once: a variable changed later waits for a restart.
    speaker_env: SpeakerEnv,
    /// Tauri event emitter for frontend notifications.
    pub tauri_emitter: Arc<TauriEventEmitter>,
    /// Tauri app handle for restart functionality.
    app_handle: Arc<RwLock<Option<AppHandle>>>,
    /// Whether network services have been started.
    services_started: Arc<AtomicBool>,
    /// Whether the app was started with --minimized flag.
    ///
    /// When true, the window should remain hidden on startup (tray-only mode).
    /// The frontend checks this via `show_main_window` command to decide
    /// whether to show the window after initialization.
    started_minimized: bool,
    /// Cached artwork source, resolved once at startup.
    ///
    /// Caches the `ArtworkSource` (not the final URL) to avoid repeated disk I/O
    /// while still computing the URL on-demand with current IP/port. This handles
    /// both auto-assigned ports and IP changes from network switches.
    cached_artwork_source: Arc<RwLock<Option<ArtworkSource>>>,
    /// The casts of this computer's own apps. Not set where they cannot be
    /// cast, and set late where the system is not ready when the app starts.
    ///
    /// They are kept here and never given to core's `AppState`, which answers
    /// the network: a client could then choose an app on this computer to
    /// listen to.
    app_casts: Arc<OfferedCasts>,
}

impl AppState {
    /// Creates a new AppState with initialized services.
    ///
    /// Delegates to `thaumic_core::bootstrap_services()` for dependency wiring.
    /// Note: Services are not started automatically. Call `start_services()`
    /// after the user acknowledges the firewall warning or skips onboarding.
    ///
    /// # Arguments
    ///
    /// * `started_minimized` - Whether the app was started with --minimized flag.
    ///   When true, the window remains hidden on startup (tray-only mode).
    ///
    /// # Panics
    ///
    /// Panics if the streaming runtime fails to initialize. This is intentional
    /// as the application cannot function without the streaming runtime.
    pub fn new(started_minimized: bool) -> Self {
        let config = Config::default();
        // Note: handle() initializes the global runtime. If you need to use
        // tauri::async_runtime::set() for a custom runtime, call it before this.
        let handle = tauri::async_runtime::handle().inner().clone();
        let services = bootstrap_services(&config, handle)
            .expect("Failed to bootstrap services - streaming runtime initialization failed");

        // Create Tauri event emitter and set it on the bridge
        let tauri_emitter = Arc::new(TauriEventEmitter::new());
        services
            .event_bridge
            .set_external_emitter(Arc::clone(&tauri_emitter) as Arc<dyn thaumic_core::EventEmitter>);

        Self {
            services,
            config: Arc::new(RwLock::new(config)),
            speaker_env: SpeakerEnv::read(),
            tauri_emitter,
            app_handle: Arc::new(RwLock::new(None)),
            services_started: Arc::new(AtomicBool::new(false)),
            started_minimized,
            cached_artwork_source: Arc::new(RwLock::new(None)),
            app_casts: Arc::default(),
        }
    }

    /// Puts `settings` into effect for each speaker's next connection, under
    /// the environment as it was at start-up, which outranks them.
    pub fn apply_settings(&self, settings: &DesktopSettings) -> CompanionSettings {
        let resolved = settings.resolved(self.speaker_env);
        resolved.apply_to(&mut self.config.write());
        resolved
    }

    /// [`Self::apply_settings`], and the start-up lines that say what each
    /// speaker setting is and where it came from.
    fn apply_settings_at_startup(&self, settings: &DesktopSettings) {
        let resolved = self.apply_settings(settings);
        if let Some(warning) = resolved.legacy_warning(false) {
            log::warn!("{warning}");
        }
        log::info!("Speaker settings, read once at start-up:");
        for line in resolved.startup_lines(SettingNames::DESKTOP) {
            log::info!("  {line}");
        }
    }

    /// Returns whether the app was started in minimized/tray-only mode.
    pub fn is_started_minimized(&self) -> bool {
        self.started_minimized
    }

    /// Returns the artwork URL to use in Sonos DIDL-Lite metadata.
    ///
    /// Uses the cached `ArtworkSource` if available, otherwise resolves it
    /// (which may involve disk I/O) and caches it. The final URL is always
    /// computed on-demand using the current IP/port from `NetworkContext`,
    /// ensuring it stays correct after IP changes or port assignment.
    #[must_use]
    pub fn artwork_metadata_url(&self) -> String {
        // Get or resolve the artwork source (caches to avoid repeated disk I/O)
        let source = {
            let cached = self.cached_artwork_source.read();
            if let Some(source) = cached.as_ref() {
                source.clone()
            } else {
                drop(cached); // Release read lock before acquiring write lock
                let resolved = self.artwork_config().resolve();
                *self.cached_artwork_source.write() = Some(resolved.clone());
                resolved
            }
        };

        // Always compute URL with current IP/port (handles IP changes and port assignment)
        let local_url = self.services.network.url_builder().artwork_url();
        source.metadata_url(&local_url)
    }

    /// Creates the artwork configuration for this app instance.
    ///
    /// Uses the app data directory if available, allowing users to customize
    /// artwork by placing `artwork.jpg` in the data directory.
    fn artwork_config(&self) -> ArtworkConfig {
        let data_dir = self
            .app_handle
            .read()
            .as_ref()
            .and_then(|h| h.path().app_data_dir().ok());

        ArtworkConfig {
            url: None, // Desktop app doesn't support external URL config yet
            data_dir,
        }
    }

    /// Sets the Tauri app handle (called during app setup).
    ///
    /// This propagates the handle to services that need it for:
    /// - Application restart functionality
    /// - Emitting frontend events
    /// - Loading manual speaker configuration
    /// - Resolving and caching artwork source
    /// - Casting this computer's apps
    pub fn set_app_handle(&self, handle: AppHandle) {
        *self.app_handle.write() = Some(handle.clone());

        // Set app handle on TauriEventEmitter for frontend events
        self.tauri_emitter.set_app_handle(handle.clone());
        self.tell_now_playing(handle.clone());

        // Set app data dir for manual speaker configuration, and apply the
        // saved settings before the server starts reading them.
        match handle.path().app_data_dir() {
            Ok(path) => {
                self.apply_settings_at_startup(&DesktopSettings::load(&path));
                self.services
                    .discovery_service
                    .set_app_data_dir(path.clone());
                self.offer_this_computer(&path, &handle);
            }
            Err(e) => {
                log::warn!(
                    "Failed to get app data dir, manual speakers and settings will not persist: {}",
                    e
                );
                // No settings file to read, but the environment still counts.
                self.apply_settings_at_startup(&DesktopSettings::default());
            }
        }

        // Resolve and cache artwork source (avoids disk I/O on every playback).
        // We cache ArtworkSource (not the URL) so the URL can be computed on-demand
        // with the current IP/port, handling both auto-assigned ports and IP changes.
        let artwork_source = self.artwork_config().resolve();
        *self.cached_artwork_source.write() = Some(artwork_source);
    }

    /// Tells the window what the casts play at every change.
    fn tell_now_playing(&self, handle: AppHandle) {
        let coordinator = Arc::clone(&self.services.stream_coordinator);
        let mut changes = coordinator.watch_now_playing();
        tauri::async_runtime::spawn(async move {
            while changes.changed().await.is_ok() {
                if let Err(e) = handle.emit("now-playing-changed", coordinator.now_playing()) {
                    log::warn!("[AppState] Failed to emit now-playing-changed: {e}");
                }
            }
        });
    }

    /// Makes the apps of this computer ready to be cast, once that is possible.
    /// First undoes a mute that a crash left behind.
    fn offer_this_computer(&self, app_data_dir: &std::path::Path, handle: &AppHandle) {
        let (this, handle) = (self.clone(), handle.clone());
        thaumic_capture::this_computer(app_data_dir, move |computer| {
            this.cast_this_computer(computer, handle);
        });
    }

    /// Holds the casts of `computer`'s apps, and tells the window: of them now,
    /// by which it knows that apps can be cast, and of every change.
    /// Called from any thread.
    fn cast_this_computer(&self, computer: ThisComputer, handle: AppHandle) {
        let config = Arc::clone(&self.config);
        let casts = AppCasts::new(&self.services, config, computer.apps, computer.output);
        let mut state = casts.watch();
        if !self.app_casts.offer(casts) {
            return;
        }
        state.mark_changed();
        tauri::async_runtime::spawn(async move {
            while state.changed().await.is_ok() {
                let casts = state.borrow_and_update().clone();
                if let Err(e) = handle.emit("app-casts-changed", casts) {
                    log::warn!("[AppState] Failed to emit app-casts-changed: {e}");
                }
            }
        });
    }

    /// The casts of this computer's apps, where they can be cast.
    pub(crate) fn app_casts(&self) -> Option<&Arc<AppCasts>> {
        self.app_casts.get()
    }

    /// Waits for [`Self::app_casts`]: for ever where apps cannot be cast.
    pub(crate) async fn app_casts_offered(&self) -> &Arc<AppCasts> {
        self.app_casts.wait().await
    }

    /// Starts all background services (GENA renewal, topology monitor, latency monitor).
    fn start_background_tasks(&self) {
        self.services.start_background_tasks();
    }

    /// Starts network services (HTTP server and background tasks).
    ///
    /// This is idempotent - calling multiple times has no effect after the first call.
    /// Should be called after the user acknowledges the firewall warning or skips onboarding,
    /// or immediately on startup if onboarding was already completed.
    ///
    /// The HTTP server runs on a dedicated high-priority streaming runtime to ensure
    /// consistent audio delivery even during UI freezes or CPU contention.
    pub fn start_services(&self) {
        /// How long after a failed start the HTTP server is tried again.
        const SERVER_RETRY: Duration = Duration::from_secs(5);

        // Only start once - use compare_exchange for thread safety
        if self
            .services_started
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            log::debug!("Network services already started, skipping");
            return;
        }

        log::info!("Starting network services...");

        // Start background tasks (GENA renewal, topology monitor) on Tauri's runtime
        self.start_background_tasks();

        // Build the core AppState for the HTTP server
        let core_state = self.build_core_app_state();

        // Spawn HTTP server on the DEDICATED STREAMING RUNTIME
        // This runs on high-priority threads to maintain consistent audio cadence
        // even when the main Tauri runtime is starved (e.g., during UI freezes)
        //
        // It is tried again until it starts: at sign-in Windows can hold a block of ports that
        // covers all of ours, and give it back later.
        let monitor = Arc::clone(self.services.discovery_service.topology_monitor());
        self.services.streaming_runtime.spawn(async move {
            // Said once: this can go on for hours.
            let mut level = log::Level::Error;
            while let Err(e) = thaumic_core::start_server(core_state.clone()).await {
                log::log!(
                    level,
                    "Server error: {e}. Trying again every {SERVER_RETRY:?}"
                );
                level = log::Level::Debug;
                monitor.report_no_port();
                tokio::time::sleep(SERVER_RETRY).await;
            }
        });
    }

    /// Builds the core AppState for the HTTP server.
    fn build_core_app_state(&self) -> CoreAppState {
        #[allow(unused_mut)]
        let mut core_state = CoreAppState::new(
            &self.services,
            Arc::clone(&self.config),
            self.artwork_config(),
            AppInfo::new(env!("CARGO_PKG_VERSION"), AppType::Desktop),
        );

        #[cfg(windows)]
        {
            core_state.capture_factory = Some(Arc::new(WasapiCaptureFactory));
        }

        core_state
    }

    /// Ends the casts of this computer's apps for good, and returns once it has
    /// its sound back: within a second, as no speaker is waited for. If apps
    /// can be cast only later, that is refused too. Harmless to repeat.
    pub fn end_app_casts(&self) {
        self.app_casts.end();
    }

    /// Graceful shutdown - cleans up all streams and subscriptions.
    pub async fn shutdown(&self) {
        let this = self.clone();
        let _ = tokio::task::spawn_blocking(move || this.end_app_casts()).await;
        self.services.shutdown().await;
    }

    /// Restarts the application with graceful cleanup.
    ///
    /// Performs a full shutdown before restarting to ensure clean state.
    pub async fn restart(&self) {
        log::info!("[AppState] Restart requested, performing cleanup...");

        // Perform full cleanup
        self.shutdown().await;

        // Small delay to allow cleanup to propagate
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        // Trigger restart
        if let Some(handle) = self.app_handle.read().as_ref() {
            log::info!("[AppState] Restarting application...");
            tauri::process::restart(&handle.env());
        } else {
            log::error!("[AppState] Cannot restart: AppHandle not set");
        }
    }

    /// "Stop all casts", from the window and the tray: every client's, and this
    /// computer's own with those that are still starting.
    pub async fn stop_all(&self) -> StopAllOutcome {
        let host_ip = self.services.network.get_local_ip().parse().ok();
        match self.app_casts() {
            Some(casts) => casts.stop_all(host_ip).await,
            None => self.services.stop_all_casts(host_ip).await,
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new(false)
    }
}

//! The casts of this computer's apps, which may be offered only after the app
//! has started, or never.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use thaumic_core::app_cast::AppCasts;
use tokio::sync::SetOnce;

/// The casts, once they are offered, and whether they have ended for good.
#[derive(Default)]
pub(crate) struct OfferedCasts {
    casts: SetOnce<Arc<AppCasts>>,
    /// Holds for casts that are offered later too.
    ended: AtomicBool,
}

impl OfferedCasts {
    /// Takes the casts, and returns whether they can be used. Only the first
    /// are taken.
    pub(crate) fn offer(&self, casts: Arc<AppCasts>) -> bool {
        if self.casts.set(casts).is_err() {
            return false;
        }
        // Asked only now: `end` says it before it looks for casts, so one of
        // the two closes them, whichever comes first.
        let ended = self.ended.load(Ordering::SeqCst);
        if ended {
            self.end();
        }
        !ended
    }

    /// The casts, if they have been offered.
    pub(crate) fn get(&self) -> Option<&Arc<AppCasts>> {
        self.casts.get()
    }

    /// Waits for the casts: for ever where apps cannot be cast.
    pub(crate) async fn wait(&self) -> &Arc<AppCasts> {
        self.casts.wait().await
    }

    /// Ends the casts for good. If they are offered only later, they end then.
    pub(crate) fn end(&self) {
        self.ended.store(true, Ordering::SeqCst);
        if let Some(casts) = self.get() {
            casts.close();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr};

    use parking_lot::RwLock;
    use thaumic_core::app_cast::{AppCastError, AppCastRequest};
    use thaumic_core::capture::{AppAudio, CastableApp, MuteStanding, OutputMute};
    use thaumic_core::{
        bootstrap_services_with_network, AudioSource, CaptureError, Config, NetworkContext,
    };
    use tokio::sync::watch;
    use tokio_util::sync::CancellationToken;

    use super::*;

    /// A computer with no apps, whose mute does nothing.
    struct NoApps;

    impl AppAudio for NoApps {
        fn list(&self) -> Result<Vec<CastableApp>, CaptureError> {
            Ok(Vec::new())
        }

        fn open(&self, _id: &str) -> Result<Arc<dyn AudioSource>, CaptureError> {
            Err(CaptureError::AppGone)
        }
    }

    impl OutputMute for NoApps {
        fn set(&self, _muted: bool, _period: &CancellationToken) -> Result<(), CaptureError> {
            Ok(())
        }

        fn put_back(&self) {}

        fn settle(&self) -> Result<(), CaptureError> {
            Ok(())
        }

        fn standing(&self) -> watch::Receiver<MuteStanding> {
            watch::channel(MuteStanding::Off).1
        }
    }

    fn no_apps() -> Arc<AppCasts> {
        let config = Config::default();
        let network = NetworkContext::explicit(1, IpAddr::V4(Ipv4Addr::LOCALHOST));
        let runtime = tokio::runtime::Handle::current();
        let services = bootstrap_services_with_network(&config, network, runtime).unwrap();
        let config = Arc::new(RwLock::new(config));
        AppCasts::new(&services, config, Arc::new(NoApps), Arc::new(NoApps))
    }

    async fn start(casts: &OfferedCasts) -> AppCastError {
        let request = AppCastRequest {
            app_id: "none".into(),
            rooms: Vec::new(),
            start_volume: None,
            artwork_url: String::new(),
            low_delay: false,
        };
        let casts = casts.get().expect("offered");
        casts.start(request).await.unwrap_err()
    }

    /// The system can get ready while the app shuts down for a restart.
    #[tokio::test]
    async fn no_app_can_be_cast_once_the_casts_have_ended() {
        let casts = OfferedCasts::default();
        assert!(casts.offer(no_apps()));
        assert!(matches!(start(&casts).await, AppCastError::AppGone));
        casts.end();
        assert!(matches!(start(&casts).await, AppCastError::NotReady));

        let casts = OfferedCasts::default();
        casts.end();
        assert!(!casts.offer(no_apps()));
        assert!(matches!(start(&casts).await, AppCastError::NotReady));
    }
}

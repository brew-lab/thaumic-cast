//! The thread of a capture, started the same way on every system.

use std::sync::mpsc;

use thaumic_core::capture::{CaptureError, CaptureHandle};
use tokio_util::sync::CancellationToken;

/// Runs `capture` on a thread named `name`, and returns once it has begun with
/// what it then sent. It is to end when it is cancelled, or with the error that
/// ends the cast.
///
/// Blocks for as long as `capture` neither sends nor returns.
pub(crate) fn start<T: Send + 'static>(
    name: &str,
    capture: impl FnOnce(&CancellationToken, mpsc::Sender<T>) -> Result<(), CaptureError>
        + Send
        + 'static,
) -> Result<(T, CaptureHandle), CaptureError> {
    let (error_tx, mut errors) = tokio::sync::mpsc::channel(1);
    let (began_tx, began) = mpsc::channel();
    let cancel = CancellationToken::new();
    let is_over = cancel.clone();
    let thread = std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            if let Err(e) = capture(&is_over, began_tx) {
                log::warn!("The capture ended: {e}");
                let _ = error_tx.try_send(e);
            }
        })
        .map_err(|e| CaptureError::ThreadSpawn(e.to_string()))?;
    // A thread that ends before it has begun drops its sender, after which its
    // error is there.
    let Ok(sent) = began.recv() else {
        let _ = thread.join();
        return Err(errors.try_recv().unwrap_or_else(|_| {
            CaptureError::Platform("the capture ended before it began".into())
        }));
    };
    Ok((sent, CaptureHandle::new(errors, cancel, thread)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_capture_that_began_runs_until_it_is_stopped() {
        let (over_tx, over) = mpsc::channel();
        let (sent, handle) = start("test", move |cancel, began| {
            began.send(7).unwrap();
            while !cancel.is_cancelled() {
                std::thread::yield_now();
            }
            over_tx.send(()).unwrap();
            Ok(())
        })
        .unwrap();
        assert_eq!(sent, 7);
        assert!(over.try_recv().is_err());
        handle.stop_and_wait();
        assert!(over.try_recv().is_ok());
    }

    #[test]
    fn a_capture_that_never_began_says_why() {
        let failed = start::<()>("test", |_, _| Err(CaptureError::AppGone));
        assert!(matches!(failed.err(), Some(CaptureError::AppGone)));
        let silent = start::<()>("test", |_, _| Ok(()));
        assert!(matches!(silent.err(), Some(CaptureError::Platform(_))));
    }

    #[test]
    fn an_error_after_the_start_is_told() {
        let (_, mut handle) = start("test", |_, began| {
            began.send(()).unwrap();
            Err(CaptureError::ProcessExited)
        })
        .unwrap();
        let told = handle.errors.as_mut().unwrap().blocking_recv();
        assert!(matches!(told, Some(CaptureError::ProcessExited)));
    }
}

//! Retry logic for transient SOAP errors.
//!
//! Provides exponential backoff for SOAP requests that fail with
//! transient faults (701, 714, 716) or go unanswered, and the scope that lets a
//! client's speaker work stop retrying once that client has gone.

use std::future::Future;
use std::time::Duration;

use tokio_util::sync::CancellationToken;

use crate::error::SoapResult;

tokio::task_local! {
    /// Cancelled when nobody is waiting for the speaker work running in this
    /// scope any more (see [`run_abandonable`]).
    static ABANDONED: CancellationToken;
}

/// Runs `work` so that cancelling `token` abandons it at its next safe point.
///
/// A safe point is a place where stopping leaves the speakers exactly as a
/// failure there would: before a retry of a SOAP call that has already failed
/// (see [`with_retry`]), and before a start gives a speaker the stream. A SOAP
/// call already sent is never torn apart, and one that succeeded is always
/// followed through, so nothing is left playing without a session.
///
/// The scope is task-local: work moved onto another task with `tokio::spawn`
/// does not see it.
pub(crate) async fn run_abandonable<F: Future>(token: CancellationToken, work: F) -> F::Output {
    ABANDONED.scope(token, work).await
}

/// Whether the speaker work running now has been abandoned (see
/// [`run_abandonable`]). Always `false` outside such a scope: GENA, topology
/// and shutdown work is never abandoned.
pub(crate) fn abandoned() -> bool {
    ABANDONED
        .try_with(CancellationToken::is_cancelled)
        .unwrap_or(false)
}

/// Runs `work`, to be spawned on another task, in the scope this speaker work
/// runs in, if any (see [`run_abandonable`]): the same token abandons both.
pub(crate) fn abandoned_with_this<F: Future>(work: F) -> impl Future<Output = F::Output> {
    let token = ABANDONED.try_with(Clone::clone).unwrap_or_default();
    run_abandonable(token, work)
}

/// Retry delays for transient SOAP errors (exponential backoff).
const RETRY_DELAYS_MS: [u64; 3] = [200, 500, 1000];

/// Executes a SOAP request with retry logic for transient errors.
///
/// Retries on transient SOAP faults (701, 714, 716) and requests left
/// unanswered, with exponential backoff (200ms, 500ms, 1000ms). A speaker that
/// never takes the connection is not asked again.
///
/// Inside an abandoned [`run_abandonable`] scope a failed attempt is not
/// retried: the last error is returned as if the retries had run out. The
/// first attempt is always made, so a call that follows one that succeeded
/// (`Play` after `SetAVTransportURI`) is never skipped.
///
/// # Arguments
/// * `action` - Action name for logging
/// * `operation` - Closure that performs the SOAP request
pub(crate) async fn with_retry<F, Fut>(action: &str, mut operation: F) -> SoapResult<String>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = SoapResult<String>>,
{
    let mut last_error = None;
    for (attempt, &delay_ms) in std::iter::once(&0)
        .chain(RETRY_DELAYS_MS.iter())
        .enumerate()
    {
        if attempt > 0 {
            if abandoned() {
                log::info!("[Sonos] Not retrying {}: nobody is waiting for it", action);
                break;
            }
            log::info!(
                "[Sonos] Retrying {} (attempt {}/{}) after {}ms",
                action,
                attempt + 1,
                RETRY_DELAYS_MS.len() + 1,
                delay_ms
            );
            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
            if abandoned() {
                log::info!("[Sonos] Not retrying {}: nobody is waiting for it", action);
                break;
            }
        }

        match operation().await {
            Ok(r) => return Ok(r),
            Err(e) if e.is_transient() => {
                log::warn!("[Sonos] {} transient error: {}", action, e);
                last_error = Some(e);
            }
            Err(e) => return Err(e),
        }
    }

    Err(last_error.expect("only a failed attempt leads to a retry or the end of the loop"))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::sonos::soap::SoapError;

    /// A transient fault, as a speaker mid-transition answers.
    fn transient() -> SoapError {
        SoapError::Fault {
            code: Some(701),
            message: "Transition not available".to_string(),
        }
    }

    /// Runs `with_retry` on an action that always fails transiently, calling
    /// `during_attempt` inside each attempt, and returns how many were made.
    async fn attempts(during_attempt: impl Fn()) -> usize {
        let made = AtomicUsize::new(0);
        let result = with_retry("Play", || {
            made.fetch_add(1, Ordering::SeqCst);
            during_attempt();
            async { Err(transient()) }
        })
        .await;
        assert!(matches!(
            result,
            Err(SoapError::Fault {
                code: Some(701),
                ..
            })
        ));
        made.load(Ordering::SeqCst)
    }

    #[tokio::test(start_paused = true)]
    async fn outside_an_abandonable_scope_every_retry_runs() {
        assert_eq!(attempts(|| {}).await, 4);
    }

    #[tokio::test(start_paused = true)]
    async fn a_scope_that_is_not_abandoned_retries_as_usual() {
        let token = CancellationToken::new();
        assert_eq!(run_abandonable(token, attempts(|| {})).await, 4);
    }

    #[tokio::test(start_paused = true)]
    async fn work_abandoned_during_an_attempt_is_not_retried() {
        let token = CancellationToken::new();
        let cancel = token.clone();
        let made = run_abandonable(token, attempts(move || cancel.cancel())).await;
        assert_eq!(made, 1, "the failed attempt stands; no retry follows");
    }

    #[tokio::test(start_paused = true)]
    async fn work_abandoned_before_the_call_still_makes_its_first_attempt() {
        let token = CancellationToken::new();
        token.cancel();
        let made = AtomicUsize::new(0);
        let result = run_abandonable(
            token,
            with_retry("Play", || {
                made.fetch_add(1, Ordering::SeqCst);
                async { Ok(String::new()) }
            }),
        )
        .await;
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(made.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn nothing_is_abandoned_outside_a_scope() {
        assert!(!abandoned());
    }

    /// Linux drops the attempts to connect to a listener whose queue is full,
    /// which is how a speaker that is switched off looks from here.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_speaker_that_never_takes_the_connection_is_asked_once() {
        let socket = tokio::net::TcpSocket::new_v4().unwrap();
        socket.bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let listener = socket.listen(1).unwrap();
        let addr = listener.local_addr().unwrap();
        let mut queued = Vec::new();
        while let Ok(conn) = tokio::time::timeout(
            Duration::from_millis(200),
            tokio::net::TcpStream::connect(addr),
        )
        .await
        {
            queued.push(conn.unwrap());
        }

        let client = crate::bootstrap::create_http_client(Duration::from_secs(30));
        let asked = AtomicUsize::new(0);
        let result = with_retry("Play", || {
            asked.fetch_add(1, Ordering::SeqCst);
            crate::sonos::soap::soap_request(
                &client,
                "127.0.0.1",
                addr.port(),
                crate::sonos::services::SonosService::AVTransport,
                "Play",
                &[],
            )
        })
        .await;

        assert!(
            matches!(&result, Err(SoapError::Http(e)) if e.is_timeout() && e.is_connect()),
            "{result:?}"
        );
        assert_eq!(asked.load(Ordering::SeqCst), 1);
    }
}

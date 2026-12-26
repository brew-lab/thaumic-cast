//! The clock the household tests run on: real time, less the time the
//! machine was too busy to run the test.
//!
//! A household test runs its fake speakers and the real services on one
//! thread, over real sockets. When that thread is kept off the CPU for two
//! seconds, on the real clock every deadline inside those seconds has passed
//! by the time it runs again, whether or not anything was slow to answer: a
//! speaker that would have answered in a millisecond reads as silent, and is
//! dropped, probed or handed on. The product is right to do so, as it cannot
//! tell; a test must not ask it to.
//!
//! A clock paused outright will not do instead. It jumps to the next timer
//! whenever the runtime waits for a socket, so every call would time out.
//!
//! Two things follow, for whoever writes a test or the code under it:
//!
//! - Only tokio's clock keeps this time. A deadline taken from
//!   `std::time::Instant` and waited out on a tokio timer, in a test or in the
//!   product, runs out early while the machine stalls: its own clock goes on
//!   and the waits do not. Take such a deadline from `tokio::time::Instant`,
//!   which in production is the same clock. Times of audio and of round trips
//!   to a speaker stay on std's: they are measured, not waited out.
//! - A call that blocks the thread looks like a stall, as the clock moves
//!   [`LONGEST_STEP`] at most for it. So a test's upper bound catches a wait on
//!   a timer or on an answer, and not a blocking call.

use std::cell::Cell;
use std::time::{Duration, Instant};

use tokio::runtime::{Handle, Id, RuntimeFlavor};
use tokio::sync::mpsc;

thread_local! {
    /// The runtime of this thread that is on the steady clock already.
    static STEADY: Cell<Option<Id>> = const { Cell::new(None) };
}

/// How often the clock moves, in real time.
const STEP: Duration = Duration::from_millis(5);

/// The most the clock moves in a step, however long that took. Everything
/// ready to run gets a turn between two steps.
const LONGEST_STEP: Duration = Duration::from_millis(10);

/// Puts the current runtime's clock on time the test was able to run in, for
/// the rest of the test: it keeps to real time on an idle machine, and falls
/// behind it while the machine stalls. Deadlines, sleeps and
/// `tokio::time::Instant` follow it; `std::time::Instant` does not, so a test
/// that says how long something may take must measure with tokio's.
///
/// Does nothing the second time, or on a multi-threaded runtime, whose clock
/// cannot be moved. Panics if a test paused the clock itself.
pub(crate) fn run_on_steady_clock() {
    let runtime = Handle::current();
    if runtime.runtime_flavor() != RuntimeFlavor::CurrentThread
        || STEADY.replace(Some(runtime.id())) == Some(runtime.id())
    {
        return;
    }
    tokio::time::pause();
    let (step, mut steps) = mpsc::channel(1);
    // A paused clock does not jump while a blocking task is outstanding. This
    // one is for as long as the runtime runs: it ends when the task below is
    // dropped with it.
    tokio::task::spawn_blocking(move || {
        while step.blocking_send(()).is_ok() {
            std::thread::sleep(STEP);
        }
    });
    tokio::spawn(async move {
        let mut last = Instant::now();
        while steps.recv().await.is_some() {
            let now = Instant::now();
            tokio::time::advance((now - last).min(LONGEST_STEP)).await;
            last = now;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    /// Proves: an answer that comes while the thread is kept from running is
    /// in time, though the deadline has passed by the wall clock.
    #[tokio::test]
    async fn a_stall_does_not_use_up_a_deadline() {
        run_on_steady_clock();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut asking = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut answering, _) = listener.accept().await.unwrap();
        let answer = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(20)).await;
            std::thread::sleep(Duration::from_millis(400));
            tokio::task::yield_now().await;
            answering.write_all(b"!").await.unwrap();
        });

        let mut byte = [0];
        let read = asking.read_exact(&mut byte);
        let answered = tokio::time::timeout(Duration::from_millis(200), read).await;

        assert!(answered.is_ok(), "the stall ran the deadline out");
        answer.await.unwrap();
    }

    /// Proves: a deadline nothing meets does pass, and no sooner than by the
    /// wall clock: waiting for a socket does not make the clock jump.
    #[tokio::test]
    async fn a_deadline_nothing_meets_passes_no_sooner_than_in_real_time() {
        run_on_steady_clock();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (real, steady) = (Instant::now(), tokio::time::Instant::now());
        let limit = Duration::from_millis(300);

        let accepted = tokio::time::timeout(limit, listener.accept()).await;

        assert!(accepted.is_err());
        assert!(steady.elapsed() >= limit && real.elapsed() >= limit);
    }
}

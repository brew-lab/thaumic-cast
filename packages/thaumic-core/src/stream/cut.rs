//! Closing a speaker's connection from this end.
//!
//! A speaker that vanishes (unplugged, or off the network) never closes its
//! stream fetch. Once the kernel's send buffer to it is full, hyper waits for
//! the socket to take more before it polls the response body again, and a
//! dead peer never takes more: TCP gives up on it only after its
//! retransmissions run out, many minutes later (keepalive does not apply
//! while data is unacknowledged). Neither the stream ending nor core ending
//! the speaker's session reaches a body that is not polled, so the connection
//! stays open, and its playout keeps taking audio for nobody.
//!
//! So every accepted connection is wrapped in a [`Cuttable`], and cutting it
//! fails its next read or write, waking the connection's task if it is
//! waiting on the socket; hyper then drops the connection and its body.
//! Core cuts a connection only once it is done with the speaker on it (see
//! [`crate::stream::StreamState::end_deliveries_to`] and
//! [`crate::stream::STREAM_END_GRACE`]), never because a write is slow: a
//! live speaker can stall for many seconds and recover.

use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};

use futures::task::AtomicWaker;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// The switch that closes one accepted connection (see the
/// [module docs](self)).
#[derive(Default)]
pub struct ConnectionCut {
    cut: AtomicBool,
    /// The connection's task, while it waits on the socket.
    waker: AtomicWaker,
}

impl ConnectionCut {
    /// Closes the connection: its next read or write fails, and a task
    /// waiting on it is woken to find that out.
    pub fn cut(&self) {
        self.cut.store(true, Ordering::Release);
        self.waker.wake();
    }

    fn is_cut(&self) -> bool {
        self.cut.load(Ordering::Acquire)
    }

    /// Runs one poll of the connection unless it has been cut. A poll that
    /// waits registers the task, then looks again, so a cut that lands
    /// between the two is not missed.
    fn guard<T>(
        &self,
        cx: &mut Context<'_>,
        poll: impl FnOnce(&mut Context<'_>) -> Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        if self.is_cut() {
            return Poll::Ready(Err(cut_error()));
        }
        let polled = poll(cx);
        if polled.is_pending() {
            self.waker.register(cx.waker());
            if self.is_cut() {
                return Poll::Ready(Err(cut_error()));
            }
        }
        polled
    }
}

fn cut_error() -> io::Error {
    io::Error::new(
        io::ErrorKind::ConnectionAborted,
        "connection closed by core",
    )
}

/// An accepted connection that core can close (see the [module docs](self)).
pub struct Cuttable<T> {
    io: T,
    cut: Arc<ConnectionCut>,
}

impl<T> Cuttable<T> {
    /// Wraps `io`, not yet cut.
    pub fn new(io: T) -> Self {
        Self {
            io,
            cut: Arc::default(),
        }
    }

    /// The connection itself.
    pub fn get_ref(&self) -> &T {
        &self.io
    }

    /// The switch that closes it.
    pub fn cut_handle(&self) -> Arc<ConnectionCut> {
        Arc::clone(&self.cut)
    }
}

impl<T: AsyncRead + Unpin> AsyncRead for Cuttable<T> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        this.cut
            .guard(cx, |cx| Pin::new(&mut this.io).poll_read(cx, buf))
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Cuttable<T> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        this.cut
            .guard(cx, |cx| Pin::new(&mut this.io).poll_write(cx, buf))
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        this.cut.guard(cx, |cx| {
            Pin::new(&mut this.io).poll_write_vectored(cx, bufs)
        })
    }

    // Forwarded so hyper keeps writing frames without copying them together.
    fn is_write_vectored(&self) -> bool {
        self.io.is_write_vectored()
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        this.cut
            .guard(cx, |cx| Pin::new(&mut this.io).poll_flush(cx))
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().io).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    /// A write blocked on a peer that reads nothing fails as soon as the
    /// connection is cut, rather than waiting for the peer.
    #[tokio::test]
    async fn a_cut_fails_a_write_blocked_on_a_peer_that_reads_nothing() {
        let (ours, _theirs) = tokio::io::duplex(64);
        let mut conn = Cuttable::new(ours);
        let cut = conn.cut_handle();
        let writer = tokio::spawn(async move {
            loop {
                if let Err(err) = conn.write_all(&[7; 64]).await {
                    return err;
                }
            }
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(!writer.is_finished(), "the write should be blocked");

        cut.cut();

        let err = tokio::time::timeout(std::time::Duration::from_secs(1), writer)
            .await
            .expect("the cut wakes the blocked write")
            .unwrap();
        assert_eq!(err.kind(), io::ErrorKind::ConnectionAborted);
    }

    /// Reads fail once cut, so an idle kept-alive connection goes too.
    #[tokio::test]
    async fn a_cut_fails_a_waiting_read() {
        let (ours, _theirs) = tokio::io::duplex(64);
        let mut conn = Cuttable::new(ours);
        let cut = conn.cut_handle();
        let reader = tokio::spawn(async move { conn.read(&mut [0; 8]).await });
        tokio::task::yield_now().await;

        cut.cut();

        let err = tokio::time::timeout(std::time::Duration::from_secs(1), reader)
            .await
            .expect("the cut wakes the waiting read")
            .unwrap()
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::ConnectionAborted);
    }
}

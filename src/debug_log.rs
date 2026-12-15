// SPDX-License-Identifier: MIT OR Apache-2.0
//! `MCP_DEBUG_LOG`: every line read from or written to the client is appended to a file.

use std::fs::File;
use std::io::Write;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// Passes a stream through, logging each complete line as `[time] DIRECTION: line`.
pub struct Logged<T> {
    inner: T,
    log: Arc<File>,
    direction: &'static str,
    line: Vec<u8>,
}

impl<T> Logged<T> {
    pub fn new(inner: T, log: Arc<File>, direction: &'static str) -> Self {
        Self {
            inner,
            log,
            direction,
            line: Vec::new(),
        }
    }

    fn record(&mut self, bytes: &[u8]) {
        for part in bytes.split_inclusive(|b| *b == b'\n') {
            self.line.extend_from_slice(part);
            if part.ends_with(b"\n") {
                let text = String::from_utf8_lossy(&self.line);
                let text = text.trim_end();
                if !text.is_empty() {
                    let time = jiff::Timestamp::now().strftime("%Y-%m-%d %H:%M:%S%.3f");
                    // One write per entry, so the two directions do not interleave.
                    let entry = format!("[{time}] {}: {text}\n", self.direction);
                    let _ = (&*self.log).write_all(entry.as_bytes());
                }
                self.line.clear();
            }
        }
    }
}

impl<T: AsyncRead + Unpin> AsyncRead for Logged<T> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        ready!(Pin::new(&mut self.inner).poll_read(cx, buf))?;
        self.record(&buf.filled()[before..]);
        Poll::Ready(Ok(()))
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for Logged<T> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        let written = ready!(Pin::new(&mut self.inner).poll_write(cx, buf))?;
        self.record(&buf[..written]);
        Poll::Ready(Ok(written))
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

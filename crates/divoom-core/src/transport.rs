//! Transport abstraction.
//!
//! The core never touches a socket. Anything that can move bytes in both
//! directions and deliver them in order can drive a [`Session`](crate::session::Session): macOS
//! IOBluetooth RFCOMM, Android `BluetoothSocket`, a test double, or a pipe.
//!
//! Chunk boundaries do not matter — [`StreamParser`](crate::frame::StreamParser)
//! reassembles frames — but ordering and reliability do.

use crate::error::Result;

/// A bidirectional, ordered, reliable byte channel to the device.
///
/// Implementors must be safe to call from a single thread; no interior
/// thread-safety is required.
pub trait Transport {
    /// Write all of `bytes` to the device.
    ///
    /// # Errors
    /// Returns [`crate::Error::Transport`] if the link fails.
    fn send(&mut self, bytes: &[u8]) -> Result<()>;

    /// Read whatever bytes are available, blocking for at most `timeout`.
    ///
    /// Returns an empty vector when the timeout expires with no data. Returning
    /// early with partial data is fine and expected.
    ///
    /// # Errors
    /// Returns [`crate::Error::Transport`] if the link fails.
    fn recv(&mut self, timeout: std::time::Duration) -> Result<Vec<u8>>;

    /// Close the link. Must be idempotent.
    fn close(&mut self);
}

/// An in-memory transport for tests and protocol simulation.
///
/// Feed device replies with [`MockTransport::push_reply`], then inspect what the
/// session wrote with [`MockTransport::sent`].
#[derive(Debug, Default)]
pub struct MockTransport {
    inbox: Vec<u8>,
    outbox: Vec<u8>,
    closed: bool,
}

impl MockTransport {
    /// Create an empty mock.
    pub fn new() -> Self {
        Self::default()
    }

    /// Queue bytes as if the device had sent them.
    pub fn push_reply(&mut self, bytes: &[u8]) {
        self.inbox.extend_from_slice(bytes);
    }

    /// Everything the session has written so far.
    pub fn sent(&self) -> &[u8] {
        &self.outbox
    }

    /// Whether [`Transport::close`] was called.
    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// Whether the inbox has been drained.
    pub fn inbox_is_empty(&self) -> bool {
        self.inbox.is_empty()
    }
}

impl Transport for MockTransport {
    fn send(&mut self, bytes: &[u8]) -> Result<()> {
        if self.closed {
            return Err(crate::Error::Transport("transport is closed".into()));
        }
        self.outbox.extend_from_slice(bytes);
        Ok(())
    }

    fn recv(&mut self, _timeout: std::time::Duration) -> Result<Vec<u8>> {
        if self.closed {
            return Err(crate::Error::Transport("transport is closed".into()));
        }
        Ok(std::mem::take(&mut self.inbox))
    }

    fn close(&mut self) {
        self.closed = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::encode;
    use std::time::Duration;

    #[test]
    fn mock_records_writes_and_returns_replies() {
        let mut mock = MockTransport::new();
        mock.send(&encode(0x09, &[])).unwrap();
        assert_eq!(mock.sent(), &encode(0x09, &[])[..]);

        mock.push_reply(&encode(0x04, &[0x09, 0x55, 0x00]));
        let got = mock.recv(Duration::from_millis(1)).unwrap();
        assert_eq!(got, encode(0x04, &[0x09, 0x55, 0x00]));
        assert!(mock.inbox_is_empty(), "recv drains the inbox");
    }

    #[test]
    fn mock_refuses_to_send_after_close() {
        let mut mock = MockTransport::new();
        mock.close();
        assert!(mock.is_closed());
        assert!(mock.send(&[0x01]).is_err());
        assert!(mock.recv(Duration::from_millis(1)).is_err());
    }

    #[test]
    fn empty_recv_is_not_an_error() {
        let mut mock = MockTransport::new();
        assert!(mock.recv(Duration::from_millis(1)).unwrap().is_empty());
    }
}

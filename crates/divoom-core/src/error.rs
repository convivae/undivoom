//! Error types for the Divoom protocol core.

use thiserror::Error;

/// Result alias used throughout the crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Everything that can go wrong while talking to a Divoom device.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum Error {
    /// The byte stream did not contain a well-formed frame.
    #[error("malformed frame: {0}")]
    Malformed(&'static str),

    /// A payload was shorter than the command requires.
    #[error("payload too short: expected at least {expected} bytes, got {actual}")]
    ShortPayload {
        /// Minimum length the command needs.
        expected: usize,
        /// Length actually supplied.
        actual: usize,
    },

    /// A field held a value outside its documented range.
    #[error("{field} out of range: {value} (allowed {allowed})")]
    OutOfRange {
        /// Field name.
        field: &'static str,
        /// Offending value.
        value: i64,
        /// Human-readable range description.
        allowed: &'static str,
    },

    /// Raw pixel data did not match the declared frame size.
    #[error("frame {index} is {actual} bytes, expected {expected} ({width}x{height} RGB888)")]
    FrameSize {
        /// Index of the offending frame.
        index: usize,
        /// Expected byte count.
        expected: usize,
        /// Actual byte count.
        actual: usize,
        /// Panel width in pixels.
        width: u32,
        /// Panel height in pixels.
        height: u32,
    },

    /// A compressed display file exceeded what the device accepts.
    #[error("compressed display file is {actual} bytes, device limit is {limit}")]
    TooLarge {
        /// Size produced.
        actual: usize,
        /// Maximum accepted.
        limit: usize,
    },

    /// The transport failed.
    #[error("transport error: {0}")]
    Transport(String),

    /// The device did not answer in time.
    #[error("timed out waiting for {0}")]
    Timeout(String),

    /// The device answered, but not with the acknowledgement we expected.
    #[error("unexpected reply: {0}")]
    UnexpectedReply(String),

    /// JSON encoding or decoding failed.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    /// Compression is unavailable (feature disabled or compressor failed).
    #[error("compression unavailable: {0}")]
    Compression(String),
}

impl Error {
    /// Build an [`Error::OutOfRange`].
    pub(crate) fn out_of_range(field: &'static str, value: i64, allowed: &'static str) -> Self {
        Error::OutOfRange {
            field,
            value,
            allowed,
        }
    }
}

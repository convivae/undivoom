//! NewMode frame encoding, decoding and stream resynchronisation.
//!
//! Wire format:
//!
//! ```text
//! 01 | len:u16LE | cmd | payload | cksum:u16LE | 02
//! ```
//!
//! `len` counts `cmd` plus payload (so `len = payload.len() + 3` is wrong — it is
//! `payload.len() + 1` for cmd+payload... see [`encode`]). `cksum` is the sum of
//! every byte between the leading `01` and the checksum itself, modulo 2^16.
//!
//! The stream is not framed by the transport: RFCOMM delivers arbitrary chunks and
//! a stray `0x01` can appear inside a payload, so the parser resynchronises by
//! validating the trailer byte and the checksum before committing to a frame.

use crate::command::Command;
use crate::error::{Error, Result};

/// Start-of-frame marker.
pub const FRAME_START: u8 = 0x01;
/// End-of-frame marker.
pub const FRAME_END: u8 = 0x02;
/// Smallest possible frame: start + len(2) + cmd + cksum(2) + end.
const MIN_FRAME_LEN: usize = 7;
/// Largest `len` field the parser will consider, guarding against garbage lengths.
const MAX_LEN_FIELD: usize = 65535;

/// A decoded frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Command byte.
    pub cmd: u8,
    /// Payload bytes, excluding command, checksum and markers.
    pub payload: Vec<u8>,
}

impl Frame {
    /// Create a frame for `cmd` with `payload`.
    pub fn new(cmd: u8, payload: impl Into<Vec<u8>>) -> Self {
        Frame {
            cmd,
            payload: payload.into(),
        }
    }

    /// Create a frame for a typed [`Command`].
    pub fn command(cmd: Command, payload: impl Into<Vec<u8>>) -> Self {
        Frame::new(cmd.as_u8(), payload)
    }

    /// Encode to wire bytes.
    pub fn encode(&self) -> Vec<u8> {
        encode(self.cmd, &self.payload)
    }

    /// Interpret this frame as an acknowledgement.
    ///
    /// Returns `None` unless `cmd` is [`Command::Check`] and the payload carries at
    /// least the acked command byte and a status byte.
    pub fn as_ack(&self) -> Option<Ack> {
        if self.cmd != Command::Check.as_u8() || self.payload.len() < 2 {
            return None;
        }
        Some(Ack {
            acked_cmd: self.payload[0],
            status: self.payload[1],
            data: self.payload[2..].to_vec(),
        })
    }

    /// Payload interpreted as UTF-8 JSON, if this is an ack for [`Command::Json`].
    pub fn json(&self) -> Option<serde_json::Value> {
        let ack = self.as_ack()?;
        if ack.acked_cmd != Command::Json.as_u8() {
            return None;
        }
        serde_json::from_slice(&ack.data).ok()
    }
}

/// A decoded acknowledgement (`0x04` frame).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ack {
    /// The command this acknowledges.
    pub acked_cmd: u8,
    /// Status byte; `0x55` means success.
    pub status: u8,
    /// Remaining bytes, command-specific.
    pub data: Vec<u8>,
}

/// The status byte the device returns on success.
pub const STATUS_OK: u8 = 0x55;

impl Ack {
    /// Whether the device reported success.
    pub fn is_ok(&self) -> bool {
        self.status == STATUS_OK
    }

    /// Whether this acknowledges `cmd`.
    pub fn acks(&self, cmd: Command) -> bool {
        self.acked_cmd == cmd.as_u8()
    }
}

/// Encode a frame to wire bytes.
///
/// The `len` field covers `cmd` + payload + the two checksum bytes, so a
/// payload-less command encodes as `len = 3`.
///
/// # Examples
/// ```
/// use divoom_core::frame::encode;
/// // Read volume: no payload.
/// assert_eq!(encode(0x09, &[]), vec![0x01, 0x03, 0x00, 0x09, 0x0c, 0x00, 0x02]);
/// ```
pub fn encode(cmd: u8, payload: &[u8]) -> Vec<u8> {
    let len = payload.len() + 3;
    let mut out = Vec::with_capacity(len + 4);
    out.push(FRAME_START);
    out.extend_from_slice(&(len as u16).to_le_bytes());
    out.push(cmd);
    out.extend_from_slice(payload);
    let sum = out[1..].iter().map(|b| u32::from(*b)).sum::<u32>() as u16;
    out.extend_from_slice(&sum.to_le_bytes());
    out.push(FRAME_END);
    out
}

/// Decode exactly one frame from a complete buffer.
///
/// # Errors
/// Returns [`Error::Malformed`] if the buffer is not a single valid frame.
pub fn decode(bytes: &[u8]) -> Result<Frame> {
    let (frame, consumed) = decode_at(bytes, 0)?;
    if consumed != bytes.len() {
        return Err(Error::Malformed("trailing bytes after frame"));
    }
    Ok(frame)
}

/// Try to decode a frame starting at `offset`.
///
/// Returns the frame and how many bytes it consumed.
///
/// # Errors
/// Returns [`Error::Malformed`] when the bytes at `offset` are not a valid frame.
pub fn decode_at(bytes: &[u8], offset: usize) -> Result<(Frame, usize)> {
    if bytes.len() < offset + MIN_FRAME_LEN {
        return Err(Error::Malformed("buffer shorter than a minimal frame"));
    }
    let buf = &bytes[offset..];
    if buf[0] != FRAME_START {
        return Err(Error::Malformed("missing start marker"));
    }
    let len = u16::from_le_bytes([buf[1], buf[2]]) as usize;
    if !(3..=MAX_LEN_FIELD).contains(&len) {
        return Err(Error::Malformed("implausible length field"));
    }
    let total = len + 4;
    if buf.len() < total {
        return Err(Error::Malformed("buffer shorter than declared length"));
    }
    let candidate = &buf[..total];
    if candidate[total - 1] != FRAME_END {
        return Err(Error::Malformed("missing end marker"));
    }
    let expected = candidate[1..total - 3]
        .iter()
        .map(|b| u32::from(*b))
        .sum::<u32>() as u16;
    let actual = u16::from_le_bytes([candidate[total - 3], candidate[total - 2]]);
    if expected != actual {
        return Err(Error::Malformed("checksum mismatch"));
    }
    Ok((
        Frame {
            cmd: candidate[3],
            payload: candidate[4..total - 3].to_vec(),
        },
        total,
    ))
}

/// Incremental frame parser for a byte stream.
///
/// Feed whatever the transport delivers; get back complete frames. The parser
/// skips garbage and resynchronises after a false start marker or a bad checksum.
///
/// # Resynchronisation limits
///
/// A stray `0x01` inside noise can be followed by bytes that form a *plausible*
/// length field. The parser cannot disprove such a candidate until enough bytes
/// arrive to check the trailer and checksum, so it waits — and then rejects the
/// candidate and rescans. In other words it self-heals, but only once the stream
/// supplies enough bytes. When the stream goes idle the bogus candidate stays
/// buffered and the frames behind it are delayed.
///
/// [`StreamParser::with_max_len`] reduces this: candidates declaring more than the
/// bound are rejected without waiting. It is a mitigation, not a guarantee — a
/// short bogus length still stalls until the stream moves again.
///
/// This matters only for a corrupted or misaligned stream. A well-formed stream
/// never leaves residue, because each frame is drained whole.
#[derive(Debug)]
pub struct StreamParser {
    buf: Vec<u8>,
    max_len: usize,
}

impl Default for StreamParser {
    fn default() -> Self {
        StreamParser {
            buf: Vec::new(),
            max_len: MAX_LEN_FIELD,
        }
    }
}

impl StreamParser {
    /// Create a parser that accepts any length the wire format permits.
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a parser that rejects candidates longer than `max_len` bytes.
    ///
    /// Candidates exceeding this are discarded without waiting, which makes
    /// resynchronisation after a false marker immediate.
    pub fn with_max_len(max_len: usize) -> Self {
        StreamParser {
            buf: Vec::new(),
            max_len: max_len.max(3),
        }
    }

    /// Append `data` and return every complete frame it made available.
    pub fn feed(&mut self, data: &[u8]) -> Vec<Frame> {
        self.buf.extend_from_slice(data);
        let mut frames = Vec::new();
        loop {
            let Some(start) = self.buf.iter().position(|b| *b == FRAME_START) else {
                self.buf.clear();
                break;
            };
            if start > 0 {
                self.buf.drain(..start);
            }
            if self.buf.len() < MIN_FRAME_LEN {
                break;
            }
            let len = u16::from_le_bytes([self.buf[1], self.buf[2]]) as usize;
            if len < 3 || len > self.max_len {
                self.buf.drain(..1);
                continue;
            }
            let total = len + 4;
            if self.buf.len() < total {
                break; // genuinely incomplete; wait for more bytes
            }
            match decode_at(&self.buf, 0) {
                Ok((frame, consumed)) => {
                    self.buf.drain(..consumed);
                    frames.push(frame);
                }
                Err(_) => {
                    // Complete candidate with a bad trailer or checksum:
                    // drop the marker and rescan for the next one.
                    self.buf.drain(..1);
                }
            }
        }
        frames
    }

    /// Bytes buffered but not yet forming a complete frame.
    pub fn pending(&self) -> &[u8] {
        &self.buf
    }

    /// Discard buffered bytes.
    pub fn reset(&mut self) {
        self.buf.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_read_volume_golden() {
        // Captured from minitoo.py: `python3 scripts/minitoo.py vol`
        assert_eq!(encode(0x09, &[]), hex("010300090c0002"));
    }

    #[test]
    fn encodes_set_volume_zero_golden() {
        // Captured: `python3 scripts/minitoo.py vol 0`
        assert_eq!(encode(0x08, &[0x00]), hex("01040008000c0002"));
    }

    #[test]
    fn encodes_set_volume_100_golden() {
        // Captured: `python3 scripts/minitoo.py vol 100`
        assert_eq!(encode(0x08, &[100]), hex("0104000864700002"));
    }

    #[test]
    fn encodes_ext_volume_golden() {
        // Captured: `python3 scripts/minitoo.py vol 0 --ext`
        assert_eq!(encode(0xBD, &[0x34, 0x00]), hex("010500bd3400f60002"));
    }

    #[test]
    fn decodes_ack_golden() {
        // Device reply to read volume, volume 0.
        let frame = decode(&hex("01060004095500680002")).unwrap();
        assert_eq!(frame.cmd, 0x04);
        let ack = frame.as_ack().unwrap();
        assert_eq!(ack.acked_cmd, 0x09);
        assert_eq!(ack.status, STATUS_OK);
        assert_eq!(ack.data, vec![0x00]);
        assert!(ack.is_ok());
        assert!(ack.acks(Command::GetVolume));
    }

    #[test]
    fn decodes_ack_with_volume_15_golden() {
        // Device reply after setting volume 100: firmware quantises to 0..15.
        let frame = decode(&hex("0106000409550f770002")).unwrap();
        let ack = frame.as_ack().unwrap();
        assert_eq!(ack.data, vec![0x0f]);
    }

    #[test]
    fn round_trips_every_command_byte() {
        for cmd in 0u8..=0xFF {
            for len in [0usize, 1, 7, 256] {
                let payload = vec![cmd; len];
                let frame = decode(&encode(cmd, &payload)).unwrap();
                assert_eq!(frame.cmd, cmd);
                assert_eq!(frame.payload, payload);
            }
        }
    }

    #[test]
    fn rejects_bad_checksum() {
        let mut bytes = encode(0x09, &[]);
        bytes[4] ^= 0xFF;
        assert!(decode(&bytes).is_err());
    }

    #[test]
    fn rejects_missing_end_marker() {
        let mut bytes = encode(0x09, &[]);
        *bytes.last_mut().unwrap() = 0x00;
        assert!(decode(&bytes).is_err());
    }

    #[test]
    fn parser_splits_concatenated_frames() {
        let mut parser = StreamParser::new();
        let mut stream = encode(0x09, &[]);
        stream.extend(encode(0x08, &[0]));
        stream.extend(encode(0xBD, &[0x2F, 0x02]));
        let frames = parser.feed(&stream);
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].cmd, 0x09);
        assert_eq!(frames[1].cmd, 0x08);
        assert_eq!(frames[2].cmd, 0xBD);
        assert!(parser.pending().is_empty());
    }

    #[test]
    fn parser_handles_arbitrary_chunking() {
        let mut stream = encode(0x8B, &[0u8; 300]);
        stream.extend(encode(0x01, b"{\"Command\":\"Device/GetStorageStatus\"}"));
        let mut parser = StreamParser::new();
        let mut frames = Vec::new();
        for byte in &stream {
            frames.extend(parser.feed(&[*byte]));
        }
        assert_eq!(frames.len(), 2);
        assert_eq!(frames[0].cmd, 0x8B);
        assert_eq!(frames[0].payload.len(), 300);
        assert_eq!(frames[1].cmd, 0x01);
    }

    #[test]
    fn parser_resynchronises_after_complete_garbage_frame() {
        // A full-length candidate with a valid trailer but a wrong checksum.
        let mut parser = StreamParser::new();
        let mut stream = vec![0xFF, 0x01, 0x03, 0x00, 0xFF, 0x00, 0x00, 0x02];
        stream.extend(encode(0x09, &[]));
        let frames = parser.feed(&stream);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].cmd, 0x09);
        assert!(parser.pending().is_empty());
    }

    #[test]
    fn parser_recovers_from_false_marker_once_enough_bytes_arrive() {
        // Noise whose false marker declares len=513. The parser cannot disprove it
        // until 517 bytes are buffered, so the real frame behind it is delayed.
        let mut parser = StreamParser::new();
        let mut stream = vec![0xFF, 0x01, 0x01, 0x02];
        stream.extend(encode(0x09, &[]));
        assert!(
            parser.feed(&stream).is_empty(),
            "stalled on the bogus candidate"
        );
        assert!(!parser.pending().is_empty());

        // Padding completes the bogus candidate, which then fails validation.
        let frames = parser.feed(&vec![0x00; 600]);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].cmd, 0x09);
    }

    #[test]
    fn bounded_parser_rejects_overlong_candidate_immediately() {
        // The same noise, but every bogus candidate exceeds the bound, so the real
        // frame is recovered without waiting for more bytes.
        let mut stream = vec![0xFF, 0x01, 0x01, 0x02, 0xFF];
        stream.extend(encode(0x09, &[]));

        let mut bounded = StreamParser::with_max_len(512);
        let frames = bounded.feed(&stream);
        assert_eq!(frames.len(), 1, "no stall");
        assert_eq!(frames[0].cmd, 0x09);

        // The default parser still waits, because 513 is a legal length.
        let mut unbounded = StreamParser::new();
        assert!(unbounded.feed(&stream).is_empty());
    }

    #[test]
    fn bounded_parser_still_accepts_real_large_frames() {
        // 256-byte display chunk: len = 1 + 263 + 2 = 266.
        let mut parser = StreamParser::with_max_len(512);
        let frames = parser.feed(&encode(0x8B, &vec![0xAB; 263]));
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].payload.len(), 263);
    }

    #[test]
    fn parser_ignores_frame_with_corrupt_checksum_then_recovers() {
        let mut parser = StreamParser::new();
        let mut bad = encode(0x09, &[]);
        bad[4] ^= 0xFF;
        let mut stream = bad;
        stream.extend(encode(0x08, &[7]));
        let frames = parser.feed(&stream);
        assert_eq!(frames.len(), 1, "only the valid frame survives");
        assert_eq!(frames[0].cmd, 0x08);
        assert_eq!(frames[0].payload, vec![7]);
    }

    #[test]
    fn json_ack_parses() {
        // Captured reply to Device/GetStorageStatus.
        let frame = decode(&hex(
            "013a000401557b0a0922436f6d6d616e64223a09224465766963652f47657453746f72616765537461747573222c0a092246756c6c223a09300a7db41002",
        ))
        .unwrap();
        let value = frame.json().expect("json payload");
        assert_eq!(value["Command"], "Device/GetStorageStatus");
        assert_eq!(value["Full"], 0);
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }
}

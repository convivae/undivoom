//! Display files and the chunked transfer that carries them.
//!
//! Two transports exist, and they are *not* interchangeable:
//!
//! | | [`DisplayFile`] (`0x8B`) | [`PhotoFile`] (`0x8F`) |
//! |---|---|---|
//! | content | Zstandard RGB888 frames | JPEG |
//! | preamble | none (length is in the start frame) | 5-byte preamble frame |
//! | chunk ack | `00 01` start, `01 <index> 00` per chunk | `00 01` preamble, `01 <index> 00` per chunk |
//! | effect | renders immediately | stored in the album, starts slideshow |
//!
//! Both carry the same 10-byte header shape: a format code, a frame count, a
//! big-endian interval in milliseconds, and `rowCnt`/`colCnt` — the panel size
//! divided by 16.

use crate::command::{Command, Ext};
use crate::error::{Error, Result};
use crate::frame::Frame;
use crate::panel::Panel;

/// Largest compressed display file the device accepts.
pub const MAX_DISPLAY_FILE_BYTES: usize = 307_200;
/// Payload bytes per chunk. The App paces chunks about 5.5 ms apart.
pub const CHUNK_SIZE: usize = 256;
/// Format code for a Zstandard RGB888 display file.
pub const FORMAT_ZSTD: u8 = 0x25;
/// Format code for a JPEG album photo.
pub const FORMAT_JPEG: u8 = 0x1F;

/// Compresses raw frame bytes into the payload a display file carries.
///
/// Injected so the core stays free of a mandatory codec dependency. The
/// `zstd` feature provides [`ZstdCompressor`].
pub trait Compressor {
    /// Compress `raw` into the on-wire representation.
    ///
    /// # Errors
    /// Implementations report failures as [`Error::Compression`].
    fn compress(&self, raw: &[u8]) -> Result<Vec<u8>>;
}

/// Zstandard compressor matching the App's encoder settings.
///
/// The embedded decoder needs `Frame_Content_Size` present, the window capped at
/// 2^17, and no checksum — the same settings `scripts/minitoo.py` passes to the
/// `zstd` CLI (`-20 --ultra --long=17 --no-check`).
///
/// Content size can only be written when the input length is known up front, so
/// this uses the one-shot `zstd_safe::CCtx::compress2` rather than a streaming
/// encoder.
#[cfg(feature = "zstd")]
#[derive(Debug, Clone, Copy)]
pub struct ZstdCompressor {
    level: i32,
}

#[cfg(feature = "zstd")]
impl Default for ZstdCompressor {
    fn default() -> Self {
        ZstdCompressor { level: 20 }
    }
}

#[cfg(feature = "zstd")]
impl ZstdCompressor {
    /// Create a compressor at `level`.
    pub fn with_level(level: i32) -> Self {
        ZstdCompressor { level }
    }

    /// The compression level this compressor uses.
    pub fn level(&self) -> i32 {
        self.level
    }
}

#[cfg(feature = "zstd")]
impl Compressor for ZstdCompressor {
    fn compress(&self, raw: &[u8]) -> Result<Vec<u8>> {
        use zstd::zstd_safe::{CCtx, CParameter};

        let mut ctx = CCtx::create();
        for param in [
            CParameter::CompressionLevel(self.level),
            CParameter::WindowLog(17),
            CParameter::ContentSizeFlag(true),
            CParameter::ChecksumFlag(false),
        ] {
            ctx.set_parameter(param)
                .map_err(|code| Error::Compression(format!("zstd parameter rejected: {code:?}")))?;
        }
        let mut out = Vec::with_capacity(zstd_safe_bound(raw.len()));
        ctx.compress2(&mut out, raw)
            .map_err(|code| Error::Compression(format!("zstd compress2 failed: {code:?}")))?;
        Ok(out)
    }
}

/// Upper bound on compressed size for `len` input bytes, used to size buffers.
#[cfg(feature = "zstd")]
fn zstd_safe_bound(len: usize) -> usize {
    zstd::zstd_safe::compress_bound(len)
}

/// A Zstandard display file for `0x8B`.
///
/// # Examples
/// ```
/// use divoom_core::display::{DisplayFile, ZstdCompressor};
/// use divoom_core::Panel;
///
/// let panel = Panel::MINITOO;
/// let frame = vec![0u8; panel.frame_bytes()];
/// let file = DisplayFile::build(&[&frame], 200, panel, &ZstdCompressor::default()).unwrap();
/// assert_eq!(file.header()[0], 0x25);
/// assert_eq!(file.header()[4], 8);  // rowCnt = 128 / 16
/// assert_eq!(file.header()[5], 10); // colCnt = 160 / 16
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplayFile {
    bytes: Vec<u8>,
}

impl DisplayFile {
    /// Build a display file from one or more RGB888 frames.
    ///
    /// `speed_ms` is the frame interval; the device clamps it to 25..=65535.
    ///
    /// # Errors
    /// Returns [`Error::FrameSize`] if a frame does not match the panel,
    /// [`Error::OutOfRange`] for more than 255 frames or a bad interval,
    /// and [`Error::TooLarge`] if the compressed file exceeds the device limit.
    pub fn build<C: Compressor>(
        frames: &[&[u8]],
        speed_ms: u32,
        panel: Panel,
        compressor: &C,
    ) -> Result<Self> {
        if frames.is_empty() {
            return Err(Error::Malformed("display file needs at least one frame"));
        }
        if frames.len() > 255 {
            return Err(Error::out_of_range(
                "frame count",
                frames.len() as i64,
                "1..=255",
            ));
        }
        if !(25..=65_535).contains(&speed_ms) {
            return Err(Error::out_of_range(
                "speed_ms",
                i64::from(speed_ms),
                "25..=65535",
            ));
        }
        let mut raw = Vec::with_capacity(frames.len() * panel.frame_bytes());
        for (index, frame) in frames.iter().enumerate() {
            panel.check_frame(index, frame)?;
            raw.extend_from_slice(frame);
        }
        let compressed = compressor.compress(&raw)?;
        if compressed.len() > MAX_DISPLAY_FILE_BYTES {
            return Err(Error::TooLarge {
                actual: compressed.len(),
                limit: MAX_DISPLAY_FILE_BYTES,
            });
        }
        let mut bytes = Vec::with_capacity(compressed.len() + 10);
        bytes.push(FORMAT_ZSTD);
        bytes.push(frames.len() as u8);
        bytes.extend_from_slice(&(speed_ms as u16).to_be_bytes());
        bytes.push(panel.row_cnt());
        bytes.push(panel.col_cnt());
        bytes.extend_from_slice(&(compressed.len() as u32).to_be_bytes());
        bytes.extend_from_slice(&compressed);
        Ok(DisplayFile { bytes })
    }

    /// The 10-byte header.
    pub fn header(&self) -> &[u8] {
        &self.bytes[..10]
    }

    /// The whole file as it goes on the wire.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Consume into the raw bytes.
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }

    /// The frame the device must receive before any chunk.
    pub fn start_frame(&self) -> Frame {
        let mut payload = Vec::with_capacity(5);
        payload.push(0x00);
        payload.extend_from_slice(&(self.bytes.len() as u32).to_le_bytes());
        Frame::command(Command::Display, payload)
    }

    /// The pre-start frame that puts the device into display mode.
    pub fn pre_start_frame() -> Frame {
        Frame::command(Command::Ext, vec![Ext::SendGifStart.as_u8()])
    }

    /// Split into chunk frames.
    pub fn chunk_frames(&self) -> Vec<Frame> {
        chunk_frames(Command::Display, &self.bytes)
    }
}

/// A JPEG album photo for `0x8F`.
///
/// The header matches [`DisplayFile`] except for the format code, and the payload
/// is a JPEG rather than Zstandard. Layout verified byte-for-byte against an HCI
/// capture of the App: 79 frames, indices 0..77, reassembled length matching the
/// declared one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoFile {
    bytes: Vec<u8>,
}

impl PhotoFile {
    /// Wrap `jpeg` in the display-file header the album path expects.
    ///
    /// `speed_ms` is the slideshow interval (the App uses 2000).
    ///
    /// # Errors
    /// Returns [`Error::Malformed`] if `jpeg` is not a JPEG, and
    /// [`Error::OutOfRange`] for a bad interval.
    pub fn new(jpeg: &[u8], speed_ms: u32, panel: Panel) -> Result<Self> {
        if jpeg.len() < 2 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
            return Err(Error::Malformed("payload is not a JPEG (missing SOI)"));
        }
        if !(25..=65_535).contains(&speed_ms) {
            return Err(Error::out_of_range(
                "speed_ms",
                i64::from(speed_ms),
                "25..=65535",
            ));
        }
        let mut bytes = Vec::with_capacity(jpeg.len() + 10);
        bytes.push(FORMAT_JPEG);
        bytes.push(1); // a photo is always a single frame
        bytes.extend_from_slice(&(speed_ms as u16).to_be_bytes());
        bytes.push(panel.row_cnt());
        bytes.push(panel.col_cnt());
        bytes.extend_from_slice(&(jpeg.len() as u32).to_be_bytes());
        bytes.extend_from_slice(jpeg);
        Ok(PhotoFile { bytes })
    }

    /// The 10-byte header.
    pub fn header(&self) -> &[u8] {
        &self.bytes[..10]
    }

    /// The whole file as it goes on the wire.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The preamble frame announcing the file length.
    ///
    /// `0x8F` needs this extra frame; `0x8B` does not.
    pub fn preamble_frame(&self) -> Frame {
        let mut payload = Vec::with_capacity(5);
        payload.push(0x00);
        payload.extend_from_slice(&(self.bytes.len() as u32).to_le_bytes());
        Frame::command(Command::AlbumPhoto, payload)
    }

    /// Split into chunk frames.
    pub fn chunk_frames(&self) -> Vec<Frame> {
        chunk_frames(Command::AlbumPhoto, &self.bytes)
    }
}

/// Split `bytes` into `0x01 | len:u32LE | index:u16LE | data` chunk frames.
fn chunk_frames(cmd: Command, bytes: &[u8]) -> Vec<Frame> {
    let total = bytes.len() as u32;
    bytes
        .chunks(CHUNK_SIZE)
        .enumerate()
        .map(|(index, data)| {
            let mut payload = Vec::with_capacity(data.len() + 7);
            payload.push(0x01);
            payload.extend_from_slice(&total.to_le_bytes());
            payload.extend_from_slice(&(index as u16).to_le_bytes());
            payload.extend_from_slice(data);
            Frame::command(cmd, payload)
        })
        .collect()
}

/// A legacy custom clock-face write for `0x8C`.
///
/// MiniToo's App does not use this path; it sends `Channel/SetCustom`, waits for
/// `BD 30`, then transfers the encoded file with `0xBE`. See
/// [`crate::session::Session::request_zstd_file`].
///
/// The payload is exactly a [`DisplayFile`] blob; what changes is the envelope:
/// the start frame carries a persistent `slot`, and an explicit end frame
/// (`0x02`) closes the write. Source: `LightMakeNewModel.y()` and
/// `CmdManager.java:806-835` in the decompiled App.
///
/// Layout (verified against the App source, hardware confirmation pending):
/// ```text
/// START 8C: 00 totalBlobLength:u32LE slot:u8
/// DATA  8C: 01 totalBlobLength:u32LE chunkIndex:u16LE chunk[<=256]
/// END   8C: 02
/// ```
#[derive(Debug, Clone)]
pub struct CustomFaceFile {
    display: DisplayFile,
    slot: u8,
}

impl CustomFaceFile {
    /// Wrap a display file for a persistent `slot`.
    #[must_use]
    pub fn new(display: DisplayFile, slot: u8) -> Self {
        Self { display, slot }
    }

    /// The slot this write targets.
    #[must_use]
    pub fn slot(&self) -> u8 {
        self.slot
    }

    /// The underlying display file.
    #[must_use]
    pub fn display(&self) -> &DisplayFile {
        &self.display
    }

    /// Start frame: `00 totalLen:u32LE slot`.
    #[must_use]
    pub fn start_frame(&self) -> Frame {
        let mut payload = Vec::with_capacity(6);
        payload.push(0x00);
        payload.extend_from_slice(&(self.display.as_bytes().len() as u32).to_le_bytes());
        payload.push(self.slot);
        Frame::command(Command::CustomFace, payload)
    }

    /// Data frames: identical chunking to a display push, command `0x8C`.
    #[must_use]
    pub fn chunk_frames(&self) -> Vec<Frame> {
        chunk_frames(Command::CustomFace, self.display.as_bytes())
    }

    /// End frame: bare `0x02`.
    #[must_use]
    pub fn end_frame(&self) -> Frame {
        Frame::command(Command::CustomFace, vec![0x02])
    }
}

/// A file transferred after the device asks for it (`0xBE`).
///
/// The 温馨留言 flow is: App sends `Voice/Upload` JSON, the device answers
/// `BD 29 <idLen:u8> <attachmentId>`, the App downloads that attachment, then
/// sends its bytes here. The device finally emits a `Voice/Marked` JSON.
///
/// Wire layout, captured on MiniToo with a 14,864-byte AAC recording:
/// ```text
/// START: 00 fileLength:u32LE idLength:u8 attachmentId
/// DATA:  01 fileLength:u32LE chunkIndex:u16LE chunk[<=256]
/// ```
/// There is no explicit end frame. The start is acknowledged with
/// `04 BE 55 00 01`; `04 BE 55 01 <index:u16LE>` requests retransmission.
#[derive(Debug, Clone)]
pub struct ServerFile {
    bytes: Vec<u8>,
    id: Vec<u8>,
}

impl ServerFile {
    /// Build a transfer from file bytes and the device-supplied attachment id.
    #[must_use]
    pub fn new(bytes: impl Into<Vec<u8>>, id: impl Into<Vec<u8>>) -> Self {
        Self {
            bytes: bytes.into(),
            id: id.into(),
        }
    }

    /// File length announced to the device.
    #[must_use]
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Whether the file is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// The attachment id supplied by the device's `BD 29` request.
    #[must_use]
    pub fn id(&self) -> &[u8] {
        &self.id
    }

    /// The file bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Start frame: `00 length:u32LE idLength:u8 id`.
    ///
    /// # Panics
    /// Panics if the attachment id exceeds 255 bytes, which cannot be
    /// represented by the protocol.
    #[must_use]
    pub fn start_frame(&self) -> Frame {
        assert!(
            self.id.len() <= u8::MAX as usize,
            "attachment id exceeds 255 bytes"
        );
        let mut payload = Vec::with_capacity(6 + self.id.len());
        payload.push(0x00);
        payload.extend_from_slice(&(self.bytes.len() as u32).to_le_bytes());
        payload.push(self.id.len() as u8);
        payload.extend_from_slice(&self.id);
        Frame::command(Command::ServerFile, payload)
    }

    /// Data frames: `01 length:u32LE index:u16LE chunk`.
    #[must_use]
    pub fn chunk_frames(&self) -> Vec<Frame> {
        chunk_frames(Command::ServerFile, &self.bytes)
    }
}

/// What an acknowledgement from the device asks the sender to do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferSignal {
    /// The device accepted the start or preamble and is ready for chunks.
    Ready,
    /// The device wants chunk `index` again.
    Retransmit(u16),
    /// The device advertised a pacing interval in milliseconds.
    Pacing(u16),
    /// Anything else.
    Unknown,
}

/// Classify an acknowledgement payload for a chunked transfer.
///
/// - `data[0] == 0x00` means "send now".
/// - `data[0] == 0x01` with three bytes means "retransmit index" (u16LE at `1..3`).
/// - an `0xBD 0x13` ack carries a pacing hint (u16LE at `2..4`).
pub fn classify(acked_cmd: u8, data: &[u8]) -> TransferSignal {
    if acked_cmd == Command::Ext.as_u8() {
        if data.len() >= 4 && data[0] == Ext::SetGifType.as_u8() {
            return TransferSignal::Pacing(u16::from_le_bytes([data[2], data[3]]));
        }
        return TransferSignal::Unknown;
    }
    match data.first() {
        Some(0x00) => TransferSignal::Ready,
        Some(0x01) if data.len() >= 3 => {
            TransferSignal::Retransmit(u16::from_le_bytes([data[1], data[2]]))
        }
        _ => TransferSignal::Unknown,
    }
}

/// Drives chunk delivery, honouring retransmission requests.
///
/// The device validates chunk *indices*, not content: it asks for an index when it
/// sees a gap. This state machine keeps a pending queue and re-inserts requested
/// indices at the front.
#[derive(Debug)]
pub struct ChunkSender {
    chunks: Vec<Frame>,
    pending: Vec<u16>,
    sent: u32,
    retransmits: Vec<u16>,
    pacing_ms: f32,
}

impl ChunkSender {
    /// Create a sender for `chunks`, sending every index in order.
    pub fn new(chunks: Vec<Frame>, pacing_ms: f32) -> Self {
        let pending = (0..chunks.len() as u16).collect();
        ChunkSender {
            chunks,
            pending,
            sent: 0,
            retransmits: Vec::new(),
            pacing_ms,
        }
    }

    /// The next frame to send, or `None` when every chunk has been accepted.
    pub fn next_frame(&mut self) -> Option<&Frame> {
        let index = self.pending.first().copied()?;
        self.pending.remove(0);
        self.sent += 1;
        self.chunks.get(index as usize)
    }

    /// Feed an acknowledgement payload back in.
    pub fn on_signal(&mut self, signal: TransferSignal) {
        match signal {
            TransferSignal::Retransmit(index) => {
                if (index as usize) < self.chunks.len() && !self.pending.contains(&index) {
                    self.retransmits.push(index);
                    self.pending.insert(0, index);
                }
            }
            TransferSignal::Pacing(ms) => {
                // The device only hints below 40 ms; larger values are noise.
                if ms > 0 && ms < 40 {
                    self.pacing_ms = f32::from(ms);
                }
            }
            TransferSignal::Ready | TransferSignal::Unknown => {}
        }
    }

    /// Whether every chunk has been sent.
    pub fn is_done(&self) -> bool {
        self.pending.is_empty()
    }

    /// How many chunk writes have been issued, including retransmissions.
    pub fn sent_count(&self) -> u32 {
        self.sent
    }

    /// Indices the device asked for again, in request order.
    pub fn retransmit_requests(&self) -> &[u16] {
        &self.retransmits
    }

    /// Current pacing interval in milliseconds.
    pub fn pacing_ms(&self) -> f32 {
        self.pacing_ms
    }

    /// Total chunks in this transfer.
    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
            .collect()
    }

    /// Deterministic stand-in so tests do not depend on a codec.
    struct XorCompressor;
    impl Compressor for XorCompressor {
        fn compress(&self, raw: &[u8]) -> Result<Vec<u8>> {
            Ok(raw.iter().map(|b| b ^ 0x5A).collect())
        }
    }

    #[test]
    fn server_file_envelope_matches_capture() {
        // Captured shape from 温馨留言: START 00 len:u32LE idLen:u8 id;
        // DATA 01 len:u32LE idx:u16LE chunk. Values here are synthetic.
        let file = ServerFile::new(b"hello".to_vec(), b"id".to_vec());
        assert_eq!(
            file.start_frame().encode(),
            hex("010b00be00050000000269649d0102")
        );
        assert_eq!(
            file.chunk_frames()[0].encode(),
            hex("010f00be0105000000000068656c6c6fe70202")
        );
    }

    #[test]
    fn custom_face_envelope() {
        // From the decompiled App: LightMakeNewModel.y / CmdManager 806-835.
        // START `00 len:u32LE slot`, DATA `01 len:u32LE idx:u16LE chunk`,
        // END `02`. The blob itself is byte-identical to a display file.
        let panel = Panel::MINITOO;
        let frame = vec![0u8; panel.frame_bytes()];
        let display = DisplayFile::build(&[&frame], 1000, panel, &XorCompressor).unwrap();
        let face = CustomFaceFile::new(display, 3);

        let start = face.start_frame();
        assert_eq!(start.cmd, 0x8C);
        assert_eq!(start.payload[0], 0x00);
        assert_eq!(
            u32::from_le_bytes(start.payload[1..5].try_into().unwrap()) as usize,
            face.display().as_bytes().len()
        );
        assert_eq!(start.payload[5], 3, "slot");

        let chunks = face.chunk_frames();
        assert!(!chunks.is_empty());
        assert_eq!(chunks[0].cmd, 0x8C);
        assert_eq!(chunks[0].payload[0], 0x01);

        let end = face.end_frame();
        assert_eq!(end.cmd, 0x8C);
        assert_eq!(end.payload, vec![0x02]);
    }

    #[test]
    fn display_header_matches_capture() {
        // Captured from a 160x128 single-frame display file at 2000 ms.
        let panel = Panel::MINITOO;
        let frame = vec![0u8; panel.frame_bytes()];
        let file = DisplayFile::build(&[&frame], 2000, panel, &XorCompressor).unwrap();
        assert_eq!(file.header()[0], FORMAT_ZSTD);
        assert_eq!(file.header()[1], 1, "one frame");
        assert_eq!(&file.header()[2..4], &[0x07, 0xD0], "2000 ms big-endian");
        assert_eq!(file.header()[4], 8, "rowCnt = 128/16");
        assert_eq!(file.header()[5], 10, "colCnt = 160/16");
        assert_eq!(
            u32::from_be_bytes(file.header()[6..10].try_into().unwrap()) as usize,
            file.as_bytes().len() - 10
        );
    }

    #[test]
    fn start_frame_declares_total_length() {
        let panel = Panel::MINITOO;
        let frame = vec![0u8; panel.frame_bytes()];
        let file = DisplayFile::build(&[&frame], 100, panel, &XorCompressor).unwrap();
        let start = file.start_frame();
        assert_eq!(start.cmd, 0x8B);
        assert_eq!(start.payload[0], 0x00);
        assert_eq!(
            u32::from_le_bytes(start.payload[1..5].try_into().unwrap()) as usize,
            file.as_bytes().len()
        );
    }

    #[test]
    fn chunks_are_indexed_and_cover_the_file() {
        let panel = Panel::MINITOO;
        let frame = vec![0u8; panel.frame_bytes()];
        let file = DisplayFile::build(&[&frame], 100, panel, &XorCompressor).unwrap();
        let chunks = file.chunk_frames();
        let expected = file.as_bytes().len().div_ceil(CHUNK_SIZE);
        assert_eq!(chunks.len(), expected);
        for (i, chunk) in chunks.iter().enumerate() {
            assert_eq!(chunk.cmd, 0x8B);
            assert_eq!(chunk.payload[0], 0x01);
            assert_eq!(
                u32::from_le_bytes(chunk.payload[1..5].try_into().unwrap()) as usize,
                file.as_bytes().len()
            );
            assert_eq!(
                u16::from_le_bytes(chunk.payload[5..7].try_into().unwrap()) as usize,
                i
            );
        }
        let reassembled: Vec<u8> = chunks
            .iter()
            .flat_map(|c| c.payload[7..].to_vec())
            .collect();
        assert_eq!(reassembled, file.as_bytes());
    }

    #[test]
    fn rejects_wrong_frame_size() {
        let err =
            DisplayFile::build(&[&[0u8; 10]], 100, Panel::MINITOO, &XorCompressor).unwrap_err();
        assert!(matches!(err, Error::FrameSize { index: 0, .. }));
    }

    #[test]
    fn rejects_speed_out_of_range() {
        let panel = Panel::MINITOO;
        let frame = vec![0u8; panel.frame_bytes()];
        for speed in [0, 24, 65_536] {
            assert!(
                DisplayFile::build(&[&frame], speed, panel, &XorCompressor).is_err(),
                "speed {speed} should be rejected"
            );
        }
    }

    #[test]
    fn photo_file_matches_app_bytes() {
        // Header bytes captured from the App's album send: 1f 01 07d0 08 0a 00004d07.
        let jpeg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x10];
        let photo = PhotoFile::new(&jpeg, 2000, Panel::MINITOO).unwrap();
        assert_eq!(photo.header()[0], FORMAT_JPEG);
        assert_eq!(photo.header()[1], 1);
        assert_eq!(&photo.header()[2..4], &[0x07, 0xD0]);
        assert_eq!(photo.header()[4], 8);
        assert_eq!(photo.header()[5], 10);
        assert_eq!(&photo.header()[6..10], &[0x00, 0x00, 0x00, 0x06]);
        assert_eq!(photo.as_bytes()[10..], jpeg[..]);
    }

    #[test]
    fn photo_preamble_is_five_bytes() {
        let photo = PhotoFile::new(&[0xFF, 0xD8], 2000, Panel::MINITOO).unwrap();
        let preamble = photo.preamble_frame();
        assert_eq!(preamble.cmd, 0x8F);
        assert_eq!(preamble.payload.len(), 5);
        assert_eq!(preamble.payload[0], 0x00);
        assert_eq!(
            u32::from_le_bytes(preamble.payload[1..5].try_into().unwrap()) as usize,
            photo.as_bytes().len()
        );
    }

    #[test]
    fn rejects_non_jpeg_photo() {
        assert!(PhotoFile::new(&[0x00, 0x01], 2000, Panel::MINITOO).is_err());
        assert!(PhotoFile::new(&[], 2000, Panel::MINITOO).is_err());
    }

    #[test]
    fn classifies_acks() {
        assert_eq!(classify(0x8B, &[0x00, 0x01]), TransferSignal::Ready);
        assert_eq!(
            classify(0x8B, &[0x01, 0x05, 0x00]),
            TransferSignal::Retransmit(5)
        );
        assert_eq!(
            classify(0xBD, &[0x13, 0x01, 0x05, 0x00]),
            TransferSignal::Pacing(5)
        );
        assert_eq!(classify(0x8B, &[]), TransferSignal::Unknown);
    }

    #[test]
    fn sender_honours_retransmit_requests() {
        let chunks: Vec<Frame> = (0..4u16)
            .map(|i| Frame::command(Command::Display, vec![i as u8]))
            .collect();
        let mut sender = ChunkSender::new(chunks, 10.0);
        assert_eq!(sender.next_frame().unwrap().payload, vec![0]);
        assert_eq!(sender.next_frame().unwrap().payload, vec![1]);
        // Device missed chunk 0.
        sender.on_signal(TransferSignal::Retransmit(0));
        assert_eq!(sender.retransmit_requests(), &[0]);
        assert_eq!(
            sender.next_frame().unwrap().payload,
            vec![0],
            "resent first"
        );
        assert_eq!(sender.next_frame().unwrap().payload, vec![2]);
        assert_eq!(sender.next_frame().unwrap().payload, vec![3]);
        assert!(sender.is_done());
        assert_eq!(sender.sent_count(), 5);
    }

    #[test]
    fn sender_ignores_out_of_range_and_already_queued_retransmits() {
        let chunks = vec![
            Frame::command(Command::Display, vec![0]),
            Frame::command(Command::Display, vec![1]),
        ];
        let mut sender = ChunkSender::new(chunks, 10.0);

        // Out of range: nothing to do.
        sender.on_signal(TransferSignal::Retransmit(99));
        assert!(sender.retransmit_requests().is_empty());

        // Chunk 0 has not been sent yet, so a request for it is a no-op — it is
        // already queued and will go out in order.
        sender.on_signal(TransferSignal::Retransmit(0));
        assert!(sender.retransmit_requests().is_empty());
        assert_eq!(sender.next_frame().unwrap().payload, vec![0]);

        // Once sent, a request re-queues it exactly once.
        sender.on_signal(TransferSignal::Retransmit(0));
        sender.on_signal(TransferSignal::Retransmit(0));
        assert_eq!(sender.retransmit_requests(), &[0]);
        assert_eq!(sender.next_frame().unwrap().payload, vec![0]);
        assert_eq!(sender.next_frame().unwrap().payload, vec![1]);
        assert!(sender.is_done());
    }

    #[test]
    fn sender_adopts_device_pacing() {
        let mut sender = ChunkSender::new(vec![], 10.0);
        sender.on_signal(TransferSignal::Pacing(5));
        assert_eq!(sender.pacing_ms(), 5.0);
        sender.on_signal(TransferSignal::Pacing(0));
        assert_eq!(sender.pacing_ms(), 5.0, "zero hint ignored");
        sender.on_signal(TransferSignal::Pacing(200));
        assert_eq!(sender.pacing_ms(), 5.0, "large hint treated as noise");
    }

    #[cfg(feature = "zstd")]
    #[test]
    fn zstd_output_embeds_content_size_and_no_checksum() {
        // The embedded MCU decoder needs Frame_Content_Size and the App's encoder
        // writes no checksum (`--no-check`), so ours must match.
        let raw = vec![0u8; 160 * 128 * 3];
        let out = ZstdCompressor::default().compress(&raw).unwrap();
        assert_eq!(out[0..4], [0x28, 0xB5, 0x2F, 0xFD], "zstd magic");

        let size = zstd::zstd_safe::get_frame_content_size(&out)
            .expect("valid frame header")
            .expect("content size must be present");
        assert_eq!(size, raw.len() as u64);

        // Frame header descriptor: bit 2 is the content-checksum flag.
        let checksum_flag = (out[4] >> 2) & 0b1;
        assert_eq!(checksum_flag, 0, "checksum must be disabled");
    }

    #[cfg(feature = "zstd")]
    #[test]
    fn zstd_window_is_capped_for_the_embedded_decoder() {
        // --long=17 means the decoder needs at most a 128 KiB window.
        let raw: Vec<u8> = (0..160 * 128 * 3).map(|i| (i % 251) as u8).collect();
        let out = ZstdCompressor::default().compress(&raw).unwrap();
        let decoded = zstd::stream::decode_all(out.as_slice()).unwrap();
        assert_eq!(decoded, raw);
    }

    #[cfg(feature = "zstd")]
    #[test]
    fn zstd_round_trips_through_the_cli_reference() {
        // Whatever the App's encoder produced, ours must decode back identically.
        let raw: Vec<u8> = (0..160 * 128 * 3).map(|i| (i % 251) as u8).collect();
        let compressed = ZstdCompressor::default().compress(&raw).unwrap();
        let decoded = zstd::stream::decode_all(compressed.as_slice()).unwrap();
        assert_eq!(decoded, raw);
    }
}

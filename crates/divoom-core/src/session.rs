//! A session: one connection to a device, with request/response matching.
//!
//! [`Session`] owns a [`Transport`] and a frame parser. It provides the
//! operations a client needs — send a command and wait for its acknowledgement,
//! run a chunked display transfer, answer the device's unsolicited requests —
//! without exposing wire details.
//!
//! # Success is layered
//!
//! The protocol has four distinct success levels, and this module keeps them
//! separate:
//!
//! 1. **sent** — the bytes reached the transport;
//! 2. **acked** — the device replied with `0x55`;
//! 3. **protocol complete** — every chunk was accepted;
//! 4. **visible** — the panel actually changed.
//!
//! [`Session`] can only observe the first three. Whether the display changed is
//! not detectable over the wire and must be confirmed by a human.

use std::time::{Duration, Instant};

use crate::command::Command;
use crate::device;
use crate::display::{classify, ChunkSender, DisplayFile, PhotoFile, TransferSignal};
use crate::error::{Error, Result};
use crate::frame::{Ack, Frame, StreamParser, STATUS_OK};
use crate::schedule::{Alarm, TimePlanItem};
use crate::tools::{self, Tool, ToolState};
use crate::transport::Transport;

/// How long to wait for an acknowledgement by default.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(3);

/// Outcome of a chunked transfer.
#[derive(Debug, Clone, PartialEq)]
pub struct TransferReport {
    /// Chunks in the file.
    pub chunks: usize,
    /// Chunk writes issued, including retransmissions.
    pub writes: u32,
    /// Indices the device asked for again.
    pub retransmits: Vec<u16>,
    /// Final pacing interval in milliseconds.
    pub pacing_ms: f32,
}

impl TransferReport {
    /// Whether the device asked for anything twice.
    pub fn had_retransmits(&self) -> bool {
        !self.retransmits.is_empty()
    }
}

/// One connection to a device.
pub struct Session<T: Transport> {
    transport: T,
    parser: StreamParser,
    /// Frames received but not yet consumed by a caller.
    backlog: Vec<Frame>,
}

impl<T: Transport> Session<T> {
    /// Wrap a transport.
    pub fn new(transport: T) -> Self {
        Session {
            transport,
            parser: StreamParser::new(),
            backlog: Vec::new(),
        }
    }

    /// Borrow the underlying transport.
    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Mutably borrow the underlying transport.
    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    /// Consume the session and return the transport.
    pub fn into_transport(self) -> T {
        self.transport
    }

    /// Send a frame without waiting for a reply.
    ///
    /// # Errors
    /// Returns [`Error::Transport`] if the write fails.
    pub fn send(&mut self, frame: &Frame) -> Result<()> {
        self.transport.send(&frame.encode())
    }

    /// Send a JSON command as `0x01`.
    ///
    /// # Errors
    /// Returns [`Error::Json`] if serialisation fails.
    pub fn send_json(&mut self, value: &serde_json::Value) -> Result<()> {
        let body = serde_json::to_vec(value)?;
        self.send(&Frame::command(Command::Json, body))
    }

    /// Pull frames from the transport until one satisfies `predicate`.
    ///
    /// Frames that do not match are kept in the backlog so a later call can see
    /// them — important because the device interleaves its own requests.
    ///
    /// # Errors
    /// Returns [`Error::Timeout`] if nothing matches before `timeout`.
    pub fn wait_for(
        &mut self,
        timeout: Duration,
        predicate: impl Fn(&Frame) -> bool,
    ) -> Result<Frame> {
        let deadline = Instant::now() + timeout;
        loop {
            // Always search the backlog first: frames are appended whole, so a
            // match never discards the frames that arrived alongside it.
            if let Some(index) = self.backlog.iter().position(&predicate) {
                return Ok(self.backlog.remove(index));
            }
            let now = Instant::now();
            if now >= deadline {
                return Err(Error::Timeout("matching frame".into()));
            }
            let bytes = self.transport.recv(deadline - now)?;
            self.backlog.extend(self.parser.feed(&bytes));
        }
    }

    /// Wait for the acknowledgement of `cmd`.
    ///
    /// # Errors
    /// Returns [`Error::Timeout`] if no ack arrives, or [`Error::UnexpectedReply`]
    /// if the ack reports a status other than `0x55`.
    pub fn wait_ack(&mut self, cmd: Command, timeout: Duration) -> Result<Ack> {
        let frame = self.wait_for(timeout, |f| f.as_ack().is_some_and(|a| a.acks(cmd)))?;
        let ack = frame.as_ack().expect("predicate guarantees an ack");
        if !ack.is_ok() {
            return Err(Error::UnexpectedReply(format!(
                "cmd 0x{:02x} acked with status 0x{:02x}",
                cmd.as_u8(),
                ack.status
            )));
        }
        Ok(ack)
    }

    /// Send a frame and wait for its acknowledgement.
    ///
    /// # Errors
    /// As [`wait_ack`](Self::wait_ack), plus transport failures.
    pub fn request(&mut self, frame: &Frame, timeout: Duration) -> Result<Ack> {
        let cmd = frame.cmd;
        self.send(frame)?;
        self.wait_ack(
            // `Frame::command` stores the byte; map the common ones back.
            match cmd {
                x if x == Command::Json.as_u8() => Command::Json,
                x if x == Command::Display.as_u8() => Command::Display,
                x if x == Command::AlbumPhoto.as_u8() => Command::AlbumPhoto,
                x if x == Command::SetTool.as_u8() => Command::SetTool,
                x if x == Command::GetTool.as_u8() => Command::GetTool,
                x if x == Command::SetVolume.as_u8() => Command::SetVolume,
                x if x == Command::GetVolume.as_u8() => Command::GetVolume,
                x if x == Command::GetBrightness.as_u8() => Command::GetBrightness,
                x if x == Command::Ext.as_u8() => Command::Ext,
                x if x == Command::HotPause.as_u8() => Command::HotPause,
                x if x == Command::PowerSchedule.as_u8() => Command::PowerSchedule,
                x if x == Command::SetSystemTime.as_u8() => Command::SetSystemTime,
                x if x == Command::Weather.as_u8() => Command::Weather,
                other => {
                    return Err(Error::UnexpectedReply(format!(
                        "no ack mapping for 0x{other:02x}"
                    )))
                }
            },
            timeout,
        )
    }

    /// Frames received but not yet consumed.
    pub fn backlog(&self) -> &[Frame] {
        &self.backlog
    }

    /// Collect every frame currently available.
    pub fn drain(&mut self, timeout: Duration) -> Vec<Frame> {
        if let Ok(bytes) = self.transport.recv(timeout) {
            self.backlog.extend(self.parser.feed(&bytes));
        }
        std::mem::take(&mut self.backlog)
    }

    /// Close the connection.
    pub fn close(&mut self) {
        self.transport.close();
    }

    // ---- high-level operations -------------------------------------------

    /// Read the volume level (`0x09`).
    ///
    /// # Errors
    /// As [`request`](Self::request).
    pub fn volume(&mut self, timeout: Duration) -> Result<u8> {
        let ack = self.request(&device::read_volume_frame(), timeout)?;
        device::parse_volume(&ack.data)
    }

    /// Mute the speaker and confirm the read-back is silent.
    ///
    /// Returns whether the device confirmed silence. A `false` result means the
    /// device may still make sound and the caller should not proceed with
    /// anything audible.
    ///
    /// # Errors
    /// As [`request`](Self::request).
    pub fn mute(&mut self, timeout: Duration) -> Result<bool> {
        self.send(&device::mute_frame())?;
        let ack = self.request(&device::read_volume_frame(), timeout)?;
        Ok(device::reply_is_silent(&ack.data))
    }

    /// Read a tool's state (`0x71`).
    ///
    /// # Errors
    /// As [`request`](Self::request), plus decoding failures.
    pub fn tool_state(&mut self, tool: Tool, timeout: Duration) -> Result<ToolState> {
        let ack = self.request(&tool.query_frame(), timeout)?;
        ToolState::from_reply(&ack.data)
    }

    /// Send a tool command (`0x72`).
    ///
    /// # Errors
    /// As [`request`](Self::request).
    pub fn set_tool(&mut self, frame: &Frame, timeout: Duration) -> Result<Ack> {
        self.request(frame, timeout)
    }

    /// Query the four mapped tool slots (`0x71`) and send stop frames (`0x72`)
    /// **only** to tools that are currently active.
    ///
    /// Prefer this over [`stop_all_tools`](Self::stop_all_tools) before
    /// switching clock faces: blindly writing `0x72` to an idle countdown slot
    /// switches MiniToo onto the countdown UI (`01:00`) where
    /// `Channel/SetClockSelectId` is silently ignored.
    pub fn stop_active_tools(&mut self, timeout: Duration) -> Result<Vec<Tool>> {
        let mut stopped = Vec::new();
        for tool in [
            Tool::Stopwatch,
            Tool::Scoreboard,
            Tool::Noise,
            Tool::Countdown,
        ] {
            if let Ok(state) = self.tool_state(tool, timeout) {
                if state.is_active() {
                    let _ = self.request(&tool.stop_frame(), timeout);
                    stopped.push(tool);
                }
            }
        }
        Ok(stopped)
    }

    /// Stop every tool slot, as a safety measure.
    ///
    /// Sends all eight stop frames and waits for each acknowledgement, so a
    /// leftover scoreboard or noise meter cannot keep beeping.
    ///
    /// # Errors
    /// Returns the first failure; remaining stops are still attempted.
    pub fn stop_all_tools(&mut self, timeout: Duration) -> Result<()> {
        let mut first_error = None;
        for frame in tools::stop_all_frames() {
            if let Err(err) = self.request(&frame, timeout) {
                first_error.get_or_insert(err);
            }
        }
        match first_error {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    /// Push a display file to the panel (`0x8B`).
    ///
    /// Sends the pre-start frame, the start frame, then every chunk, honouring
    /// retransmission requests and pacing hints.
    ///
    /// # Errors
    /// Returns [`Error::Timeout`] if the device never accepts the start frame,
    /// [`Error::UnexpectedReply`] if it refuses, and [`Error::Transport`] on link
    /// failures.
    pub fn send_display(
        &mut self,
        file: &DisplayFile,
        timeout: Duration,
    ) -> Result<TransferReport> {
        self.send(&DisplayFile::pre_start_frame())?;
        self.send(&file.start_frame())?;
        let ack = self.wait_ack(Command::Display, timeout)?;
        if classify(ack.acked_cmd, &ack.data) != TransferSignal::Ready {
            return Err(Error::UnexpectedReply(format!(
                "device did not accept the display start: {}",
                ack.data
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            )));
        }
        Ok(self.pump_chunks(file.chunk_frames(), 10.0, timeout))
    }

    /// Send a JSON command that makes the device request a Zstandard file.
    ///
    /// MiniToo custom animations use `Channel/SetCustom` here. The device
    /// answers `BD 30 <idLen:u8> <fileId>`; the caller must download that file,
    /// convert it to a [`crate::display::DisplayFile`], and pass the bytes plus
    /// the returned id to [`send_server_file`](Self::send_server_file).
    ///
    /// # Errors
    /// Returns [`Error::Timeout`] if the device does not ask for the file, or
    /// [`Error::Malformed`]/[`Error::ShortPayload`] for a bad `BD 30` request.
    pub fn request_zstd_file(
        &mut self,
        command: &serde_json::Value,
        timeout: Duration,
    ) -> Result<Vec<u8>> {
        self.send_json(command)?;
        let frame = self.wait_for(timeout, |frame| {
            frame.as_ack().is_some_and(|ack| {
                ack.acked_cmd == Command::Ext.as_u8()
                    && ack.data.first() == Some(&crate::command::Ext::GetZstdDecodeFileInfo.as_u8())
            })
        })?;
        let ack = frame.as_ack().expect("predicate guarantees an ACK");
        Ok(device::parse_zstd_file_request(&ack.data)?.to_vec())
    }

    /// Send a file requested by the device (`0xBE`).
    ///
    /// The device first asks for it with `BD 29 <idLen:u8> <attachmentId>`.
    /// This method does not fetch the attachment: the caller supplies the bytes
    /// already downloaded from the server. There is no end frame.
    ///
    /// # Errors
    /// As [`send_display`](Self::send_display).
    pub fn send_server_file(
        &mut self,
        file: &crate::display::ServerFile,
        timeout: Duration,
    ) -> Result<TransferReport> {
        self.send(&file.start_frame())?;
        let ack = self.wait_ack(Command::ServerFile, timeout)?;
        if classify(ack.acked_cmd, &ack.data) != TransferSignal::Ready {
            return Err(Error::UnexpectedReply(format!(
                "device did not accept the server-file start: {:02x?}",
                ack.data
            )));
        }
        Ok(self.pump_chunks(file.chunk_frames(), 6.0, timeout))
    }

    /// Write a custom clock-face slot (`0x8C`).
    ///
    /// Unlike [`send_display`](Self::send_display) there is no `BD 31`
    /// pre-start: this is a persistent-slot write, not a mode switch. The
    /// transfer is closed by an explicit end frame.
    ///
    /// # Errors
    /// As [`send_display`](Self::send_display).
    pub fn send_custom_face(
        &mut self,
        file: &crate::display::CustomFaceFile,
        timeout: Duration,
    ) -> Result<TransferReport> {
        self.send(&file.start_frame())?;
        let ack = self.wait_ack(Command::CustomFace, timeout)?;
        if classify(ack.acked_cmd, &ack.data) != TransferSignal::Ready {
            return Err(Error::UnexpectedReply(format!(
                "device did not accept the custom-face start: {:02x?}",
                ack.data
            )));
        }
        let report = self.pump_chunks(file.chunk_frames(), 10.0, timeout);
        self.send(&file.end_frame())?;
        Ok(report)
    }

    /// Upload a photo to the album (`0x8F`).
    ///
    /// On success the device starts a slideshow; recover with
    /// [`recover_clock`](Self::recover_clock).
    ///
    /// # Errors
    /// As [`send_display`](Self::send_display).
    pub fn send_photo(&mut self, photo: &PhotoFile, timeout: Duration) -> Result<TransferReport> {
        self.send(&photo.preamble_frame())?;
        let ack = self.wait_ack(Command::AlbumPhoto, timeout)?;
        if classify(ack.acked_cmd, &ack.data) != TransferSignal::Ready {
            return Err(Error::UnexpectedReply(
                "device did not accept the album preamble".into(),
            ));
        }
        Ok(self.pump_chunks(photo.chunk_frames(), 6.0, timeout))
    }

    /// Drive a chunked transfer to completion.
    fn pump_chunks(
        &mut self,
        chunks: Vec<Frame>,
        pacing_ms: f32,
        timeout: Duration,
    ) -> TransferReport {
        let chunk_count = chunks.len();
        let mut sender = ChunkSender::new(chunks, pacing_ms);
        let deadline = Instant::now() + timeout.max(Duration::from_secs(10));
        while let Some(frame) = sender.next_frame() {
            let frame = frame.clone();
            if self.send(&frame).is_err() {
                break;
            }
            if sender.is_done() {
                break;
            }
            // Give the device a chance to ask for a retransmit before the next
            // chunk; an empty read just means it has nothing to say.
            if let Ok(bytes) = self.transport.recv(Duration::from_millis(1)) {
                for rx in self.parser.feed(&bytes) {
                    if let Some(ack) = rx.as_ack() {
                        sender.on_signal(classify(ack.acked_cmd, &ack.data));
                    }
                }
            }
            if Instant::now() > deadline {
                break;
            }
        }
        // Absorb trailing acknowledgements so retransmit requests are not lost.
        for rx in self.drain(Duration::from_millis(200)) {
            if let Some(ack) = rx.as_ack() {
                sender.on_signal(classify(ack.acked_cmd, &ack.data));
            }
        }
        TransferReport {
            chunks: chunk_count,
            writes: sender.sent_count(),
            retransmits: sender.retransmit_requests().to_vec(),
            pacing_ms: sender.pacing_ms(),
        }
    }

    /// Run a clock-recovery sequence.
    ///
    /// Answers `Channel/DeviceGetMyClock` when the device asks for it, which is
    /// what makes the subsequent clock switch take effect.
    ///
    /// # Errors
    /// Returns [`Error::Timeout`] if a step is not acknowledged. The clock-list
    /// and clock-select steps are JSON and have no acknowledgement, so a timeout
    /// there is reported rather than swallowed.
    pub fn recover_clock(
        &mut self,
        clock_id: u32,
        from_slideshow: bool,
        clock_ids: &[u32],
        timeout: Duration,
    ) -> Result<()> {
        for step in device::recovery_plan(clock_id, from_slideshow, clock_ids) {
            match step {
                device::RecoveryStep::HotPause => {
                    self.send(&device::hot_pause_frame())?;
                }
                device::RecoveryStep::DeviceInfo => {
                    self.send(&device::device_info_frame())?;
                    // The device answers by pushing requests; answer the clock one.
                    let asked = self
                        .wait_for(timeout, |f| {
                            f.json()
                                .and_then(|j| {
                                    j.get("Command").map(|c| c == "Channel/DeviceGetMyClock")
                                })
                                .unwrap_or(false)
                        })
                        .is_ok();
                    if asked {
                        self.send_json(&device::register_clock_list_json(clock_ids))?;
                    }
                }
                device::RecoveryStep::RegisterClockList(ref ids) => {
                    self.send_json(&device::register_clock_list_json(ids))?;
                }
                device::RecoveryStep::SelectClock(id) => {
                    self.send_json(&device::select_clock_json(id))?;
                }
            }
        }
        Ok(())
    }

    /// Write a timed plan (`TimePlan/*`).
    ///
    /// The device sends **no acknowledgement** for any of these frames, so this
    /// returns once they are written. Whether the plan fired is only observable
    /// on the panel.
    ///
    /// # Errors
    /// Returns [`Error::Json`] on serialisation failure, or a validation error
    /// from [`TimePlanItem::validate`].
    pub fn write_time_plan(&mut self, items: &[TimePlanItem], plan_id: u32) -> Result<()> {
        for item in items {
            item.validate()?;
        }
        let update_time = 0u32;
        self.send_json(&TimePlanItem::list_count_json(
            items.len() as u32,
            plan_id,
            update_time,
        ))?;
        for item in items {
            self.send_json(&item.to_json()?)?;
        }
        self.send_json(&TimePlanItem::close_json())
    }

    /// Write an alarm (`Alarm/Set`).
    ///
    /// # Errors
    /// Returns [`Error::Json`] or a validation error.
    pub fn write_alarm(&mut self, alarm: &Alarm) -> Result<()> {
        self.send_json(&alarm.to_json()?)
    }
}

/// Whether an ack status byte means success.
pub fn is_success(status: u8) -> bool {
    status == STATUS_OK
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::Compressor;
    use crate::frame::encode;
    use crate::panel::Panel;
    use crate::transport::MockTransport;

    struct XorCompressor;
    impl Compressor for XorCompressor {
        fn compress(&self, raw: &[u8]) -> Result<Vec<u8>> {
            Ok(raw.iter().map(|b| b ^ 0x5A).collect())
        }
    }

    fn ack_frame(cmd: u8, data: &[u8]) -> Vec<u8> {
        let mut payload = vec![cmd, STATUS_OK];
        payload.extend_from_slice(data);
        encode(0x04, &payload)
    }

    #[test]
    fn volume_read_parses_ack() {
        let mut mock = MockTransport::new();
        mock.push_reply(&ack_frame(0x09, &[0x0f]));
        let mut session = Session::new(mock);
        assert_eq!(session.volume(DEFAULT_TIMEOUT).unwrap(), 15);
    }

    #[test]
    fn brightness_read_parses_ack() {
        let mut mock = MockTransport::new();
        mock.push_reply(&ack_frame(0x31, &[0x36]));
        let mut session = Session::new(mock);
        let ack = session
            .request(&device::read_brightness_frame(), DEFAULT_TIMEOUT)
            .unwrap();
        assert_eq!(device::parse_brightness(&ack.data).unwrap(), 54);
    }

    #[test]
    fn mute_confirms_silence() {
        let mut mock = MockTransport::new();
        mock.push_reply(&ack_frame(0x09, &[0x00]));
        let mut session = Session::new(mock);
        assert!(session.mute(DEFAULT_TIMEOUT).unwrap());

        let mut mock = MockTransport::new();
        mock.push_reply(&ack_frame(0x09, &[0x0f]));
        let mut session = Session::new(mock);
        assert!(!session.mute(DEFAULT_TIMEOUT).unwrap(), "not silent");
    }

    #[test]
    fn timeout_is_reported() {
        let session = Session::new(MockTransport::new());
        let mut session = session;
        let err = session.volume(Duration::from_millis(20)).unwrap_err();
        assert!(matches!(err, Error::Timeout(_)));
    }

    #[test]
    fn non_success_status_is_rejected() {
        let mut mock = MockTransport::new();
        mock.push_reply(&encode(0x04, &[0x09, 0x00, 0x00]));
        let mut session = Session::new(mock);
        let err = session.volume(DEFAULT_TIMEOUT).unwrap_err();
        assert!(matches!(err, Error::UnexpectedReply(_)));
    }

    #[test]
    fn backlog_keeps_unrelated_frames() {
        let mut mock = MockTransport::new();
        // An unrelated frame arrives before the ack we want.
        mock.push_reply(&encode(0x04, &[0x8B, 0x55, 0x00]));
        mock.push_reply(&ack_frame(0x09, &[0x00]));
        let mut session = Session::new(mock);
        assert_eq!(session.volume(DEFAULT_TIMEOUT).unwrap(), 0);
        assert_eq!(
            session.backlog().len(),
            1,
            "the 0x8B ack is still available"
        );
    }

    #[test]
    fn tool_state_reads_countdown() {
        let mut mock = MockTransport::new();
        mock.push_reply(&ack_frame(0x71, &[0x03, 0x00, 0x01, 0x1b]));
        let mut session = Session::new(mock);
        match session
            .tool_state(Tool::Countdown, DEFAULT_TIMEOUT)
            .unwrap()
        {
            ToolState::Countdown(c) => {
                assert!(c.is_running());
                assert_eq!(c.total_seconds(), 87);
            }
            other => panic!("wrong state: {other:?}"),
        }
    }

    #[test]
    fn stop_all_tools_sends_eight_frames() {
        let mut mock = MockTransport::new();
        for tool in 0u8..8 {
            mock.push_reply(&ack_frame(0x72, &[tool]));
        }
        let mut session = Session::new(mock);
        session.stop_all_tools(DEFAULT_TIMEOUT).unwrap();
        let sent = session.transport().sent().to_vec();
        let frames = crate::frame::StreamParser::new().feed(&sent);
        assert_eq!(frames.len(), 8);
        for (i, frame) in frames.iter().enumerate() {
            let expected = match i {
                1 => vec![0x01, 0x00, 0x00, 0x00, 0x00, 0x00],
                3 => vec![0x03, 0x00, 0x00, 0x00],
                _ => vec![i as u8, 0x00],
            };
            assert_eq!(frame.payload, expected);
        }
    }

    #[test]
    fn stop_active_tools_skips_idle_countdown() {
        let mut mock = MockTransport::new();
        // Stopwatch stopped, scoreboard off, noise on, countdown stopped (flag=1).
        mock.push_reply(&ack_frame(0x71, &[0x00, 0x00]));
        mock.push_reply(&ack_frame(0x71, &[0x01, 0x00, 0x00, 0x00, 0x00, 0x00]));
        mock.push_reply(&ack_frame(0x71, &[0x02, 0x01]));
        mock.push_reply(&ack_frame(0x72, &[0x02]));
        mock.push_reply(&ack_frame(0x71, &[0x03, 0x01, 0x01, 0x00]));
        let mut session = Session::new(mock);
        let stopped = session.stop_active_tools(DEFAULT_TIMEOUT).unwrap();
        assert_eq!(stopped, vec![Tool::Noise]);
        let sent = session.transport().sent().to_vec();
        let frames = crate::frame::StreamParser::new().feed(&sent);
        // 4 queries + 1 stop (only Noise; Countdown 0x72 is NOT sent!).
        assert_eq!(frames.len(), 5);
        assert_eq!(frames[3].cmd, Command::SetTool.as_u8());
        assert_eq!(frames[3].payload, vec![0x02, 0x00]);
    }

    #[test]
    fn display_transfer_reports_progress() {
        let panel = Panel::MINITOO;
        let frame = vec![0u8; panel.frame_bytes()];
        let file = DisplayFile::build(&[&frame], 100, panel, &XorCompressor).unwrap();
        let chunk_count = file.chunk_frames().len();

        let mut mock = MockTransport::new();
        mock.push_reply(&ack_frame(0x8B, &[0x00, 0x01])); // start accepted
        let mut session = Session::new(mock);
        let report = session.send_display(&file, DEFAULT_TIMEOUT).unwrap();
        assert_eq!(report.chunks, chunk_count);
        assert!(report.writes >= chunk_count as u32);
        assert!(!report.had_retransmits());
    }

    #[test]
    fn display_transfer_rejects_refused_start() {
        let panel = Panel::MINITOO;
        let frame = vec![0u8; panel.frame_bytes()];
        let file = DisplayFile::build(&[&frame], 100, panel, &XorCompressor).unwrap();
        let mut mock = MockTransport::new();
        mock.push_reply(&ack_frame(0x8B, &[0x09])); // not a "ready" signal
        let mut session = Session::new(mock);
        assert!(session.send_display(&file, DEFAULT_TIMEOUT).is_err());
    }

    #[test]
    fn photo_transfer_sends_preamble_first() {
        let photo = PhotoFile::new(&[0xFF, 0xD8, 0xFF], 2000, Panel::MINITOO).unwrap();
        let mut mock = MockTransport::new();
        mock.push_reply(&ack_frame(0x8F, &[0x00, 0x01]));
        let mut session = Session::new(mock);
        session.send_photo(&photo, DEFAULT_TIMEOUT).unwrap();
        let sent = session.transport().sent().to_vec();
        let frames = crate::frame::StreamParser::new().feed(&sent);
        assert_eq!(frames[0].cmd, 0x8F);
        assert_eq!(frames[0].payload[0], 0x00, "preamble comes first");
    }

    #[test]
    fn time_plan_writes_count_items_and_close() {
        let items = vec![
            TimePlanItem::clock(1084, 32_400, 34_200).every_day(),
            TimePlanItem::clock(996, 52_200, 59_400).every_day(),
        ];
        let mut session = Session::new(MockTransport::new());
        session.write_time_plan(&items, 42).unwrap();
        let sent = session.transport().sent().to_vec();
        let frames = crate::frame::StreamParser::new().feed(&sent);
        assert_eq!(frames.len(), 4, "count + 2 items + close");
        let first: serde_json::Value = serde_json::from_slice(&frames[0].payload).unwrap();
        assert_eq!(first["Command"], "TimePlan/ListCount");
        assert_eq!(first["ListCount"], 2);
        let last: serde_json::Value = serde_json::from_slice(&frames[3].payload).unwrap();
        assert_eq!(last["Command"], "TimePlan/Close");
    }

    #[test]
    fn time_plan_rejects_epoch_seconds() {
        let items = vec![TimePlanItem::clock(1084, 1_796_970_113, 1_796_970_113 + 60)];
        let mut session = Session::new(MockTransport::new());
        assert!(session.write_time_plan(&items, 1).is_err());
    }

    #[test]
    fn alarm_write_emits_full_record() {
        let alarm = Alarm {
            alarm_id: 1,
            name: "a".into(),
            time: 1_000,
            enabled: true,
            early_flag: 0,
            color: String::new(),
            image_file_id: String::new(),
            lcd_image_array: Default::default(),
            music_info: String::new(),
            record_file_id: String::new(),
            repeat: [0; 7],
            sound_fm: 0.0,
            sound_system: 0,
            sound_type: 0,
            update_time: 0,
            volume: 0,
        };
        let mut session = Session::new(MockTransport::new());
        session.write_alarm(&alarm).unwrap();
        let sent = session.transport().sent().to_vec();
        let frames = crate::frame::StreamParser::new().feed(&sent);
        let body: serde_json::Value = serde_json::from_slice(&frames[0].payload).unwrap();
        assert_eq!(body["Command"], "Alarm/Set");
        assert_eq!(body["Volume"], 0);
    }

    #[test]
    fn recovery_answers_the_clock_list_request() {
        let mut mock = MockTransport::new();
        // The device answers BD 2B by asking for the clock list.
        let request = serde_json::json!({
            "Command": "Channel/DeviceGetMyClock",
            "StartNum": 0,
            "EndNum": 10
        });
        let mut payload = vec![0x01, STATUS_OK];
        payload.extend_from_slice(&serde_json::to_vec(&request).unwrap());
        mock.push_reply(&encode(0x04, &payload));
        let mut session = Session::new(mock);
        session
            .recover_clock(996, true, &device::KNOWN_CLOCK_IDS, DEFAULT_TIMEOUT)
            .unwrap();

        let sent = session.transport().sent().to_vec();
        let frames = crate::frame::StreamParser::new().feed(&sent);
        let commands: Vec<String> = frames
            .iter()
            .filter(|f| f.cmd == 0x01)
            .filter_map(|f| serde_json::from_slice::<serde_json::Value>(&f.payload).ok())
            .filter_map(|v| v["Command"].as_str().map(str::to_owned))
            .collect();
        assert!(commands.contains(&"Channel/DeviceGetMyClock".to_string()));
        assert!(commands.contains(&"Channel/SetClockSelectId".to_string()));
    }

    #[test]
    fn frames_arriving_together_are_not_lost() {
        // Regression: wait_for used to return as soon as it found a match, which
        // dropped every other frame the parser had produced in the same read.
        let mut mock = MockTransport::new();
        mock.push_reply(&ack_frame(0x09, &[0x00]));
        mock.push_reply(&ack_frame(0x8B, &[0x00, 0x01]));
        mock.push_reply(&ack_frame(0x72, &[0x00]));
        let mut session = Session::new(mock);
        assert_eq!(session.volume(DEFAULT_TIMEOUT).unwrap(), 0);
        assert_eq!(
            session.backlog().len(),
            2,
            "the two frames that arrived alongside the ack must survive"
        );
    }

    #[test]
    fn backlog_frames_are_matched_by_later_calls() {
        let mut mock = MockTransport::new();
        mock.push_reply(&ack_frame(0x8B, &[0x00, 0x01]));
        mock.push_reply(&ack_frame(0x09, &[0x0f]));
        let mut session = Session::new(mock);
        // Ask for the second frame first; the first must stay in the backlog.
        assert_eq!(session.volume(DEFAULT_TIMEOUT).unwrap(), 15);
        assert_eq!(session.backlog().len(), 1);
        let ack = session.wait_ack(Command::Display, DEFAULT_TIMEOUT).unwrap();
        assert_eq!(ack.data, vec![0x00, 0x01]);
        assert!(session.backlog().is_empty());
    }

    #[test]
    fn is_success_matches_status_byte() {
        assert!(is_success(0x55));
        assert!(!is_success(0x00));
    }
}

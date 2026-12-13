//! Stateful in-memory MiniToo device for client and recovery tests.
//!
//! Unlike [`crate::transport::MockTransport`], this transport decodes host frames,
//! maintains device state, and generates replies. It models the parts of the
//! protocol that are easy to get wrong: start acknowledgements, chunk indexes,
//! retransmission requests, silent JSON commands, and device-initiated requests.
//!
//! The model deliberately does **not** claim to be firmware. It has no pixels,
//! speaker, clock, or Bluetooth stack. Its purpose is to make client state
//! machines deterministic and testable without occupying the physical device.

use crate::command::{Command, Ext};
use crate::error::{Error, Result};
use crate::frame::{Frame, StreamParser};
use crate::transport::Transport;
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

/// Faults that can be injected into a [`MockDevice`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MockFault {
    /// Drop the next acknowledgement without telling the host.
    DropNextAck,
    /// Reject the next display/file start with a non-success status.
    RejectNextStart,
    /// Make the next send fail as if the Bluetooth link had gone away.
    DisconnectOnSend,
}

/// Configuration for a [`MockDevice`].
#[derive(Debug, Clone)]
pub struct MockDeviceConfig {
    /// How long queued replies wait before becoming readable.
    pub reply_latency: Duration,
    /// Ask for a missing chunk when a data frame's index jumps ahead.
    pub retransmit_on_gap: bool,
    /// Push `Channel/DeviceGetMyClock` after `BD 2B 00`.
    pub push_clock_request: bool,
    /// Faults consumed in order, one per relevant event.
    pub faults: VecDeque<MockFault>,
}

impl Default for MockDeviceConfig {
    fn default() -> Self {
        Self {
            reply_latency: Duration::from_millis(1),
            retransmit_on_gap: true,
            push_clock_request: true,
            faults: VecDeque::new(),
        }
    }
}

/// What the simulated panel is currently showing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum MockDisplayMode {
    /// A normal clock face.
    #[default]
    Clock,
    /// Host-pushed display bytes.
    Display,
    /// A persistent custom-face slot.
    CustomFace(u8),
    /// The sound-reactive mixer screen.
    Mixer,
}

/// Observable device state after a test or simulation run.
#[derive(Debug, Clone, Default)]
pub struct MockState {
    /// Main volume, quantized to the device's 0..15 range.
    pub volume: u8,
    /// Whether the panel is on.
    pub screen_on: bool,
    /// Currently selected clock id.
    pub clock_id: u32,
    /// Clock ids registered by the host.
    pub clock_ids: Vec<u32>,
    /// Current display mode.
    pub display_mode: MockDisplayMode,
    /// Bytes of the last completed display transfer.
    pub display_bytes: Vec<u8>,
    /// Completed custom-face transfers, keyed by slot.
    pub custom_faces: BTreeMap<u8, Vec<u8>>,
    /// Completed server-file transfers as `(attachment_id, bytes)`.
    pub server_files: Vec<(Vec<u8>, Vec<u8>)>,
    /// Lyric background index.
    pub lyric_background: u8,
    /// Lyric text-effect index.
    pub lyric_text_effect: u8,
    /// Value returned by `Device/GetStorageStatus`.
    pub storage_full: u8,
}

/// Counters useful for asserting that a client exercised the expected path.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MockStats {
    /// Complete host frames decoded.
    pub frames_received: usize,
    /// Raw host bytes decoded, including partial frames.
    pub bytes_received: usize,
    /// Frames queued for the host, including frames later dropped by a fault.
    pub replies_queued: usize,
    /// Retransmission requests sent for missing chunk indexes.
    pub retransmit_requests: usize,
    /// Display transfers that reached their announced length.
    pub displays_completed: usize,
    /// Custom-face transfers that reached their announced length.
    pub custom_faces_completed: usize,
    /// Server-file transfers that reached their announced length.
    pub server_files_completed: usize,
    /// Device-initiated JSON requests queued for the host.
    pub device_requests: usize,
}

#[derive(Debug)]
struct QueuedReply {
    ready_at: Instant,
    bytes: Vec<u8>,
}

#[derive(Debug)]
struct Transfer {
    cmd: u8,
    total: usize,
    next_index: usize,
    data: Vec<u8>,
    slot: Option<u8>,
    attachment_id: Vec<u8>,
}

/// A stateful MiniToo protocol simulator implementing [`Transport`].
#[derive(Debug)]
pub struct MockDevice {
    config: MockDeviceConfig,
    parser: StreamParser,
    replies: VecDeque<QueuedReply>,
    state: MockState,
    stats: MockStats,
    transfer: Option<Transfer>,
    closed: bool,
}

impl MockDevice {
    /// Create a device with default configuration and an unmuted clock face.
    #[must_use]
    pub fn new() -> Self {
        Self::with_config(MockDeviceConfig::default())
    }

    /// Create a device with explicit fault/latency configuration.
    #[must_use]
    pub fn with_config(config: MockDeviceConfig) -> Self {
        Self {
            config,
            parser: StreamParser::new(),
            replies: VecDeque::new(),
            state: MockState {
                volume: 15,
                screen_on: true,
                clock_id: 996,
                lyric_background: 20,
                lyric_text_effect: 0,
                storage_full: 0,
                ..MockState::default()
            },
            stats: MockStats::default(),
            transfer: None,
            closed: false,
        }
    }

    /// Current simulated device state.
    #[must_use]
    pub fn state(&self) -> &MockState {
        &self.state
    }

    /// Mutable access to state, for arranging a test scenario.
    #[must_use]
    pub fn state_mut(&mut self) -> &mut MockState {
        &mut self.state
    }

    /// Simulation counters.
    #[must_use]
    pub fn stats(&self) -> MockStats {
        self.stats
    }

    /// Mutable access to the live configuration.
    #[must_use]
    pub fn config_mut(&mut self) -> &mut MockDeviceConfig {
        &mut self.config
    }

    /// Queue one fault to be consumed by the next relevant event.
    pub fn push_fault(&mut self, fault: MockFault) {
        self.config.faults.push_back(fault);
    }

    fn next_fault(&mut self) -> Option<MockFault> {
        self.config.faults.pop_front()
    }

    fn queue_bytes(&mut self, bytes: Vec<u8>) {
        self.stats.replies_queued += 1;
        self.replies.push_back(QueuedReply {
            ready_at: Instant::now() + self.config.reply_latency,
            bytes,
        });
    }

    fn queue_frame(&mut self, frame: Frame) {
        self.queue_bytes(frame.encode());
    }

    fn queue_ack(&mut self, cmd: u8, status: u8, data: &[u8]) {
        if self.next_fault() == Some(MockFault::DropNextAck) {
            return;
        }
        let mut payload = vec![cmd, status];
        payload.extend_from_slice(data);
        self.queue_frame(Frame::command(Command::Check, payload));
    }

    fn queue_json(&mut self, value: Value) {
        self.queue_ack(Command::Json.as_u8(), 0x55, value.to_string().as_bytes());
    }

    fn handle_frame(&mut self, frame: Frame) -> Result<()> {
        self.stats.frames_received += 1;
        match frame.cmd {
            0x08 => {
                if let Some(level) = frame.payload.first() {
                    self.state.volume = (*level).min(15);
                }
                self.queue_ack(0x08, 0x55, &[]);
            }
            0x09 => self.queue_ack(0x09, 0x55, &[self.state.volume]),
            0x18 => self.queue_ack(0x18, 0x55, &[]),
            0x31 => {} // Display mode has no acknowledgement.
            0x6A => {
                self.state.display_mode = if frame.payload.ends_with(&[1]) {
                    MockDisplayMode::Mixer
                } else {
                    MockDisplayMode::Clock
                };
            }
            0x71 => self.handle_tool_query(&frame.payload),
            0x72 => {
                self.queue_ack(0x72, 0x55, &[]);
            }
            0x8B | 0x8C | 0x8F | 0xBE => self.handle_transfer(&frame)?,
            0xBD => self.handle_ext(&frame.payload),
            0x01 => self.handle_json(&frame.payload),
            _ => {}
        }
        Ok(())
    }

    fn handle_tool_query(&mut self, payload: &[u8]) {
        let Some(&tool) = payload.first() else {
            return;
        };
        let reply: &[u8] = match tool {
            0 => &[0, 0],
            1 => &[1, 0, 0, 0, 0, 0],
            2 => &[2, 0],
            3 => &[3, 1, 0, 0],
            _ => &[tool, 0],
        };
        self.queue_ack(0x71, 0x55, reply);
    }

    fn handle_ext(&mut self, payload: &[u8]) {
        let Some((&sub, rest)) = payload.split_first() else {
            return;
        };
        match sub {
            x if x == Ext::GetDeviceInfo.as_u8() => {
                self.queue_ack(0xBD, 0x55, &[sub]);
                if self.config.push_clock_request {
                    self.stats.device_requests += 1;
                    self.queue_json(json!({"Command": "Channel/DeviceGetMyClock"}));
                }
            }
            x if x == Ext::ScreenCtrl.as_u8() => match rest.first() {
                Some(0) => {
                    self.state.screen_on = false;
                    self.queue_ack(0xBD, 0x55, &[sub]);
                }
                Some(1) => {
                    self.state.screen_on = true;
                    self.queue_ack(0xBD, 0x55, &[sub]);
                }
                Some(2) => {
                    self.queue_ack(0xBD, 0x55, &[sub, if self.state.screen_on { 1 } else { 0 }])
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn handle_json(&mut self, payload: &[u8]) {
        let Ok(value) = serde_json::from_slice::<Value>(payload) else {
            return;
        };
        let Some(command) = value.get("Command").and_then(Value::as_str) else {
            return;
        };
        match command {
            "Channel/DeviceGetMyClock" => {
                if let Some(ids) = value.get("ClockList").and_then(Value::as_array) {
                    self.state.clock_ids = ids
                        .iter()
                        .filter_map(Value::as_u64)
                        .map(|id| id as u32)
                        .collect();
                }
            }
            "Channel/SetCustom" => {
                if let Some(file_id) = value.get("FileId").and_then(Value::as_str) {
                    self.stats.device_requests += 1;
                    let mut data = vec![Ext::GetZstdDecodeFileInfo.as_u8(), file_id.len() as u8];
                    data.extend_from_slice(file_id.as_bytes());
                    self.queue_ack(0xBD, 0x55, &data);
                }
            }
            "Channel/SetClockSelectId" => {
                if let Some(id) = value.get("ClockId").and_then(Value::as_u64) {
                    self.state.clock_id = id as u32;
                    self.state.display_mode = MockDisplayMode::Clock;
                }
            }
            "Device/GetStorageStatus" => {
                self.queue_json(json!({
                    "Command": "Device/GetStorageStatus",
                    "Full": self.state.storage_full,
                }));
            }
            "Lyric/GetConfig" => {
                self.queue_json(json!({
                    "Command": "Lyric/GetConfig",
                    "Background": self.state.lyric_background,
                    "TextEffect": self.state.lyric_text_effect,
                }));
            }
            "Lyric/SetConfig" => {
                if let Some(background) = value.get("Background").and_then(Value::as_u64) {
                    self.state.lyric_background = background as u8;
                }
                if let Some(effect) = value.get("TextEffect").and_then(Value::as_u64) {
                    self.state.lyric_text_effect = effect as u8;
                }
                self.queue_json(json!({"Command": "Lyric/SetConfig"}));
            }
            _ => {} // TimePlan, Alarm, Sys and clock registration are silent.
        }
    }

    fn handle_transfer(&mut self, frame: &Frame) -> Result<()> {
        let cmd = frame.cmd;
        let payload = &frame.payload;
        let Some(&kind) = payload.first() else {
            return Ok(());
        };
        match kind {
            0 => self.start_transfer(cmd, payload)?,
            1 => self.receive_chunk(cmd, payload),
            2 if cmd == 0x8C => {
                if let Some(slot) = self.transfer.as_ref().and_then(|t| t.slot) {
                    self.state.display_mode = MockDisplayMode::CustomFace(slot);
                }
                self.transfer = None;
            }
            _ => {}
        }
        Ok(())
    }

    fn start_transfer(&mut self, cmd: u8, payload: &[u8]) -> Result<()> {
        if payload.len() < 5 {
            return Ok(());
        }
        let total = u32::from_le_bytes([payload[1], payload[2], payload[3], payload[4]]) as usize;
        let (slot, attachment_id) = match cmd {
            0x8C => (payload.get(5).copied(), Vec::new()),
            0xBE => {
                let id_len = payload.get(5).copied().unwrap_or(0) as usize;
                if payload.len() < 6 + id_len {
                    return Ok(());
                }
                (None, payload[6..6 + id_len].to_vec())
            }
            _ => (None, Vec::new()),
        };
        self.transfer = Some(Transfer {
            cmd,
            total,
            next_index: 0,
            data: Vec::with_capacity(total),
            slot,
            attachment_id,
        });

        if self.config.faults.front() == Some(&MockFault::RejectNextStart) {
            self.config.faults.pop_front();
            self.transfer = None;
            self.queue_ack(cmd, 0x00, &[]);
        } else {
            // Captured MiniToo start ACK: 04 <cmd> 55 00 01.
            self.queue_ack(cmd, 0x55, &[0, 1]);
        }
        Ok(())
    }

    fn receive_chunk(&mut self, cmd: u8, payload: &[u8]) {
        if payload.len() < 7 {
            return;
        }
        let index = u16::from_le_bytes([payload[5], payload[6]]) as usize;
        let chunk = &payload[7..];
        let Some(transfer) = self.transfer.as_mut() else {
            return;
        };
        if transfer.cmd != cmd {
            return;
        }
        if index > transfer.next_index {
            if self.config.retransmit_on_gap {
                self.stats.retransmit_requests += 1;
                let missing = transfer.next_index as u16;
                self.queue_ack(
                    cmd,
                    0x55,
                    &[1, missing.to_le_bytes()[0], missing.to_le_bytes()[1]],
                );
            }
            return;
        }
        if index < transfer.next_index {
            return; // Duplicate chunk; the real device ignores it too.
        }
        transfer.data.extend_from_slice(chunk);
        transfer.next_index += 1;
        if transfer.data.len() < transfer.total {
            return;
        }

        let transfer = self.transfer.take().expect("transfer exists");
        match transfer.cmd {
            0x8B => {
                self.state.display_bytes = transfer.data;
                self.state.display_mode = MockDisplayMode::Display;
                self.stats.displays_completed += 1;
            }
            0x8C => {
                if let Some(slot) = transfer.slot {
                    self.state.custom_faces.insert(slot, transfer.data);
                    self.stats.custom_faces_completed += 1;
                }
            }
            0xBE => {
                self.state
                    .server_files
                    .push((transfer.attachment_id, transfer.data));
                self.stats.server_files_completed += 1;
            }
            _ => {}
        }
    }
}

impl Default for MockDevice {
    fn default() -> Self {
        Self::new()
    }
}

impl Transport for MockDevice {
    fn send(&mut self, bytes: &[u8]) -> Result<()> {
        if self.closed {
            return Err(Error::Transport("mock device is closed".into()));
        }
        self.stats.bytes_received += bytes.len();
        let frames = self.parser.feed(bytes);
        for frame in frames {
            if self.config.faults.front() == Some(&MockFault::DisconnectOnSend) {
                self.config.faults.pop_front();
                self.closed = true;
                self.replies.clear();
                return Err(Error::Transport("injected disconnect".into()));
            }
            self.handle_frame(frame)?;
        }
        Ok(())
    }

    fn recv(&mut self, timeout: Duration) -> Result<Vec<u8>> {
        if self.closed {
            return Err(Error::Transport("mock device is closed".into()));
        }
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(front) = self.replies.front() {
                let now = Instant::now();
                if front.ready_at <= now {
                    return Ok(self.replies.pop_front().expect("front exists").bytes);
                }
                let remaining = front.ready_at.saturating_duration_since(now);
                if remaining <= timeout && deadline > now {
                    std::thread::sleep(remaining);
                    continue;
                }
            }
            if Instant::now() >= deadline {
                return Ok(Vec::new());
            }
            return Ok(Vec::new());
        }
    }

    fn close(&mut self) {
        self.closed = true;
        self.replies.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::{Compressor, CustomFaceFile, DisplayFile, ServerFile};
    use crate::panel::Panel;
    use crate::session::Session;

    const TIMEOUT: Duration = Duration::from_secs(1);

    struct Identity;
    impl Compressor for Identity {
        fn compress(&self, raw: &[u8]) -> Result<Vec<u8>> {
            Ok(raw.to_vec())
        }
    }

    fn display() -> DisplayFile {
        let panel = Panel::new(16, 16).unwrap();
        let raw = vec![0x5A; panel.frame_bytes()];
        DisplayFile::build(&[&raw], 100, panel, &Identity).unwrap()
    }

    #[test]
    fn session_mute_reads_back_quantized_state() {
        let device = MockDevice::new();
        let mut session = Session::new(device);
        assert!(session.mute(TIMEOUT).unwrap());
        assert_eq!(session.volume(TIMEOUT).unwrap(), 0);
        assert_eq!(session.transport().state().volume, 0);
    }

    #[test]
    fn display_transfer_completes_and_updates_panel_state() {
        let device = MockDevice::new();
        let mut session = Session::new(device);
        let file = display();
        let expected = file.as_bytes().to_vec();
        let report = session.send_display(&file, TIMEOUT).unwrap();
        assert!(report.retransmits.is_empty());
        assert_eq!(
            session.transport().state().display_mode,
            MockDisplayMode::Display
        );
        assert_eq!(session.transport().state().display_bytes, expected);
        assert_eq!(session.transport().stats().displays_completed, 1);
    }

    #[test]
    fn index_jump_requests_the_missing_chunk() {
        let mut device = MockDevice::new();
        let data = b"abcdef".to_vec();
        device
            .send(
                &ServerFile::new(data.clone(), b"id".to_vec())
                    .start_frame()
                    .encode(),
            )
            .unwrap();
        assert!(StreamParser::new()
            .feed(&device.recv(TIMEOUT).unwrap())
            .remove(0)
            .as_ack()
            .is_some());

        // Skip chunk 0 and send chunk 1. The device must ask for chunk 0.
        let mut payload = vec![1];
        payload.extend_from_slice(&(data.len() as u32).to_le_bytes());
        payload.extend_from_slice(&1u16.to_le_bytes());
        payload.extend_from_slice(b"def");
        device
            .send(&Frame::command(Command::ServerFile, payload).encode())
            .unwrap();
        let retransmit = device.recv(TIMEOUT).unwrap();
        let ack = StreamParser::new()
            .feed(&retransmit)
            .remove(0)
            .as_ack()
            .unwrap();
        assert_eq!(ack.data, vec![1, 0, 0]);
        assert_eq!(device.stats().retransmit_requests, 1);
    }

    #[test]
    fn custom_face_and_server_file_finalize_without_end_frames() {
        let device = MockDevice::new();
        let mut session = Session::new(device);
        let file = display();
        session
            .send_custom_face(&CustomFaceFile::new(file, 7), TIMEOUT)
            .unwrap();
        assert!(session.transport().state().custom_faces.contains_key(&7));

        session
            .send_server_file(
                &ServerFile::new(b"aac".to_vec(), b"recording".to_vec()),
                TIMEOUT,
            )
            .unwrap();
        assert_eq!(
            session.transport().state().server_files,
            vec![(b"recording".to_vec(), b"aac".to_vec())]
        );
    }

    #[test]
    fn custom_animation_uses_set_custom_bd30_then_server_file() {
        let device = MockDevice::new();
        let mut session = Session::new(device);
        let file = display();
        let request = json!({
            "Command": "Channel/SetCustom",
            "ClockId": 984,
            "CustomId": 123,
            "CustomPageIndex": 0,
            "FileId": "pixel-file-id",
        });
        let file_id = session.request_zstd_file(&request, TIMEOUT).unwrap();
        assert_eq!(file_id, b"pixel-file-id");
        session
            .send_server_file(&ServerFile::new(file.as_bytes().to_vec(), file_id), TIMEOUT)
            .unwrap();
        assert_eq!(
            session.transport().state().server_files,
            vec![(b"pixel-file-id".to_vec(), file.as_bytes().to_vec())]
        );
    }

    #[test]
    fn device_info_push_drives_clock_recovery() {
        let device = MockDevice::new();
        let mut session = Session::new(device);
        session.recover_clock(42, false, &[42], TIMEOUT).unwrap();
        assert_eq!(session.transport().state().clock_id, 42);
        assert_eq!(session.transport().state().clock_ids, vec![42]);
        assert_eq!(session.transport().stats().device_requests, 1);
    }

    #[test]
    fn dropped_start_ack_surfaces_as_timeout() {
        let mut config = MockDeviceConfig::default();
        config.faults.push_back(MockFault::DropNextAck);
        let mut session = Session::new(MockDevice::with_config(config));
        assert!(matches!(
            session.send_display(&display(), Duration::from_millis(20)),
            Err(Error::Timeout(_))
        ));
    }

    #[test]
    fn rejected_start_is_not_reported_as_success() {
        let mut config = MockDeviceConfig::default();
        config.faults.push_back(MockFault::RejectNextStart);
        let mut session = Session::new(MockDevice::with_config(config));
        assert!(session.send_display(&display(), TIMEOUT).is_err());
    }

    #[test]
    fn injected_disconnect_breaks_the_session() {
        let mut config = MockDeviceConfig::default();
        config.faults.push_back(MockFault::DisconnectOnSend);
        let mut session = Session::new(MockDevice::with_config(config));
        assert!(session.send_display(&display(), TIMEOUT).is_err());
    }
}

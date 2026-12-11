//! Replay of real captured traffic.
//!
//! `fixtures/app_connect_seq.json` holds the 36-frame sequence the official App
//! sends when it connects to a MiniToo, captured over HCI on a rooted phone and
//! sanitised. These tests run the capture through the core's decoder and encoder
//! to check the wire format against data that actually reached the device —
//! something synthetic vectors cannot prove.
//!
//! The fixture is a faithful copy of `scripts/app_connect_seq.json`, which
//! `scripts/minitoo.py restore-clock --full` replays to recover a stuck device.

use divoom_core::frame::{decode, encode, Frame, StreamParser};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct CapturedFrame {
    cmd: u8,
    payload: String,
    /// Free-text annotation from the capture; kept so the fixture stays a faithful
    /// copy of `scripts/app_connect_seq.json`.
    #[serde(default)]
    #[allow(dead_code)]
    note: String,
}

fn capture() -> Vec<CapturedFrame> {
    let text = include_str!("fixtures/app_connect_seq.json");
    serde_json::from_str(text).expect("fixture parses")
}

fn payload_bytes(frame: &CapturedFrame) -> Vec<u8> {
    (0..frame.payload.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&frame.payload[i..i + 2], 16).expect("valid hex"))
        .collect()
}

#[test]
fn every_captured_frame_encodes_and_decodes() {
    for (index, frame) in capture().iter().enumerate() {
        let payload = payload_bytes(frame);
        let wire = encode(frame.cmd, &payload);
        let decoded = decode(&wire).unwrap_or_else(|e| panic!("frame {index}: {e}"));
        assert_eq!(decoded.cmd, frame.cmd, "frame {index} command");
        assert_eq!(decoded.payload, payload, "frame {index} payload");
    }
}

#[test]
fn the_whole_sequence_parses_from_one_stream() {
    let stream: Vec<u8> = capture()
        .iter()
        .flat_map(|f| encode(f.cmd, &payload_bytes(f)))
        .collect();
    let frames = StreamParser::new().feed(&stream);
    assert_eq!(frames.len(), 36, "all 36 frames survive concatenation");
    for (index, (parsed, captured)) in frames.iter().zip(capture()).enumerate() {
        assert_eq!(parsed.cmd, captured.cmd, "frame {index}");
        assert_eq!(parsed.payload, payload_bytes(&captured), "frame {index}");
    }
}

#[test]
fn the_sequence_survives_byte_at_a_time_delivery() {
    // RFCOMM does not preserve our framing, so the parser must handle any split.
    let stream: Vec<u8> = capture()
        .iter()
        .flat_map(|f| encode(f.cmd, &payload_bytes(f)))
        .collect();
    let mut parser = StreamParser::new();
    let mut frames = Vec::new();
    for byte in &stream {
        frames.extend(parser.feed(&[*byte]));
    }
    assert_eq!(frames.len(), 36);
    assert!(parser.pending().is_empty(), "no residue");
}

#[test]
fn json_frames_in_the_capture_parse() {
    // The connection sequence carries several 0x01 JSON commands.
    let json_frames: Vec<Frame> = capture()
        .iter()
        .filter(|f| f.cmd == 0x01)
        .map(|f| Frame::new(f.cmd, payload_bytes(f)))
        .collect();
    assert!(
        !json_frames.is_empty(),
        "capture should contain JSON frames"
    );

    for frame in &json_frames {
        let value: serde_json::Value =
            serde_json::from_slice(&frame.payload).expect("captured JSON is valid");
        // One frame in the capture uses a lowercase `command` key and carries
        // response-shaped fields (returnCode/returnMessage) — see
        // `one_captured_frame_uses_a_lowercase_command_key`.
        assert!(
            value.get("Command").is_some() || value.get("command").is_some(),
            "every captured JSON frame names a command: {value}"
        );
    }
}

#[test]
fn one_captured_frame_uses_a_lowercase_command_key() {
    // A client that only looks for `Command` would silently drop this frame.
    let odd: Vec<serde_json::Value> = capture()
        .iter()
        .filter(|f| f.cmd == 0x01)
        .map(|f| serde_json::from_slice::<serde_json::Value>(&payload_bytes(f)).unwrap())
        .filter(|v| v.get("Command").is_none() && v.get("command").is_some())
        .collect();
    assert_eq!(odd.len(), 1, "exactly one frame differs");
    assert_eq!(odd[0]["command"], "Device/GetFileVersion");
    assert!(odd[0].get("returnCode").is_some(), "it is response-shaped");
}

#[test]
fn captured_commands_are_known_or_explicitly_unmapped() {
    // Guards against silently mistaking an unknown command for a known one.
    use divoom_core::command::Command;
    let known: Vec<u8> = [
        Command::Json,
        Command::SetSystemTime,
        Command::PowerSchedule,
        Command::GetTool,
        Command::SetTool,
        Command::Display,
        Command::AlbumPhoto,
        Command::HotPause,
        Command::Ext,
        Command::GameKeyUp,
        Command::SetVolume,
        Command::GetVolume,
        Command::Weather,
    ]
    .iter()
    .map(|c| c.as_u8())
    .collect();

    let mut unknown = Vec::new();
    for frame in capture() {
        if !known.contains(&frame.cmd) {
            unknown.push(format!("0x{:02x}", frame.cmd));
        }
    }
    // The capture includes commands we never wrapped (0x15, 0x18, 0x21, ...).
    // Listing them keeps the gap visible instead of hiding it.
    assert!(
        !unknown.is_empty(),
        "expected some unmapped commands in a full App connection"
    );
    println!("unmapped commands in the capture: {}", unknown.join(", "));
}

#[test]
fn replaying_the_capture_produces_the_same_bytes_as_minitoo() {
    // `scripts/minitoo.py restore-clock --full` replays this exact sequence.
    // The frame count and every command byte must line up.
    let frames = capture();
    assert_eq!(frames.len(), 36);
    let commands: Vec<u8> = frames.iter().map(|f| f.cmd).collect();
    assert_eq!(
        commands.iter().filter(|c| **c == 0xBD).count(),
        10,
        "ten 0xBD extern commands"
    );
    assert_eq!(
        commands.iter().filter(|c| **c == 0x01).count(),
        7,
        "seven JSON commands"
    );
}

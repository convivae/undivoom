//! Emit protocol vectors for differential testing against the Python harness.
//!
//! `scripts/diff_core.py` generates shared inputs (a raw RGB frame and a JPEG),
//! runs this example and `scripts/emit_vectors.py`, and diffs the two outputs.
//! The Python side is the hardware-verified reference; any divergence here means
//! the Rust core would put different bytes on the wire.
//!
//! Output format, one vector per line:
//!
//! ```text
//! name<TAB>hex<TAB>deadbeef
//! name<TAB>json<TAB>{"a":1}
//! ```
//!
//! Usage: `cargo run -p divoom-core --example emit_vectors -- <input-dir>`

use std::fmt::Write as _;
use std::path::PathBuf;

use divoom_core::command::{Command, Ext, ScreenState};
use divoom_core::config::SysConf;
use divoom_core::device::{self, WallClock, Weather, WeatherSample};
use divoom_core::display::{DisplayFile, PhotoFile, ZstdCompressor};
use divoom_core::frame::encode;
use divoom_core::panel::Panel;
use divoom_core::schedule::{Alarm, PowerSlot, TimePlanItem, WeekMask};
use divoom_core::tools::{Countdown, Scoreboard, Tool};

fn push_hex(lines: &mut Vec<String>, name: &str, bytes: &[u8]) {
    lines.push(format!("{}\thex\t{}", name, hex(bytes)));
}

fn push_json(lines: &mut Vec<String>, name: &str, value: serde_json::Value) {
    lines.push(format!("{}\tjson\t{}", name, canonical_json(&value)));
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Canonical JSON: sorted keys, compact, UTF-8 preserved.
fn canonical_json(value: &serde_json::Value) -> String {
    serde_json::to_string(value).expect("json serialises")
}

fn main() {
    let dir: PathBuf = std::env::args()
        .nth(1)
        .expect("usage: emit_vectors <input-dir>")
        .into();

    let mut lines: Vec<String> = Vec::new();

    // ---- raw frame encoding ------------------------------------------------
    push_hex(&mut lines, "frame/0x09/empty", &encode(0x09, &[]));
    push_hex(&mut lines, "frame/0x08/zero", &encode(0x08, &[0x00]));
    push_hex(&mut lines, "frame/0x08/100", &encode(0x08, &[100]));
    push_hex(&mut lines, "frame/0xbd/34-00", &encode(0xBD, &[0x34, 0x00]));

    let mut start = vec![0x00];
    start.extend_from_slice(&1234u32.to_le_bytes());
    push_hex(&mut lines, "frame/0x8b/start-1234", &encode(0x8B, &start));

    let mut chunk = vec![0x01];
    chunk.extend_from_slice(&20_000u32.to_le_bytes());
    chunk.extend_from_slice(&3u16.to_le_bytes());
    chunk.extend((0..256u16).map(|i| (i % 251) as u8));
    push_hex(&mut lines, "frame/0x8b/chunk3-256", &encode(0x8B, &chunk));

    // ---- time sync ---------------------------------------------------------
    let clock = WallClock {
        year: 2026,
        month: 12,
        day: 11,
        hour: 14,
        minute: 0,
        second: 0,
        weekday: 5,
    };
    push_hex(
        &mut lines,
        "time/2026-12-11T14:00:00/fri",
        &clock.to_frame().expect("valid").encode(),
    );

    // ---- power schedule ----------------------------------------------------
    let off_slot = |slot: u8, enabled: bool| PowerSlot {
        slot,
        enabled,
        power_on: false,
        hour: 0,
        minute: 0,
        days: WeekMask::NONE,
    };
    push_hex(
        &mut lines,
        "power/slot0-enable",
        &off_slot(0, true).to_frame().unwrap().encode(),
    );
    push_hex(
        &mut lines,
        "power/slot0-disable",
        &off_slot(0, false).to_frame().unwrap().encode(),
    );
    push_hex(
        &mut lines,
        "power/slot1-enable",
        &off_slot(1, true).to_frame().unwrap().encode(),
    );
    push_hex(
        &mut lines,
        "power/slot2-enable",
        &off_slot(2, true).to_frame().unwrap().encode(),
    );

    let mon_fri = PowerSlot {
        slot: 0,
        enabled: true,
        power_on: true,
        hour: 0,
        minute: 0,
        days: WeekMask::from_days([false, true, false, false, false, true, false]),
    };
    push_hex(
        &mut lines,
        "power/mon-fri-on",
        &mon_fri.to_frame().unwrap().encode(),
    );
    let hour2 = PowerSlot { hour: 2, ..mon_fri };
    push_hex(
        &mut lines,
        "power/mon-fri-on-hour2",
        &hour2.to_frame().unwrap().encode(),
    );
    push_hex(&mut lines, "power/read", &PowerSlot::read_frame().encode());

    // ---- tools -------------------------------------------------------------
    for tool in Tool::ALL {
        push_hex(
            &mut lines,
            &format!("tool/query/{}", tool.as_u8()),
            &tool.query_frame().encode(),
        );
        push_hex(
            &mut lines,
            &format!("tool/stop/{}", tool.as_u8()),
            &tool.stop_frame().encode(),
        );
    }
    let board = Scoreboard {
        on: false,
        red: 7,
        blue: 250,
    };
    push_hex(
        &mut lines,
        "tool/scoreboard/7-250",
        &board.to_frame().encode(),
    );
    push_hex(
        &mut lines,
        "tool/countdown/1m30s",
        &Countdown::start_frame(1, 30).unwrap().encode(),
    );
    push_hex(
        &mut lines,
        "tool/countdown/0m45s",
        &Countdown::start_frame(0, 45).unwrap().encode(),
    );

    // ---- weather round trip ------------------------------------------------
    let captured = hex_decode(
        "ea070c0b0e002809040a0d0a0d0a0d090d0a0d0a040c040d040c0f0c0f0c0f0c0f0d0f0d\
         060e060d060d0f0c0f0b0f0a0f0a0d0a060a040a04090f090d080d080d080d08040906080607\
         0f060f070f070f070f07040706000000",
    );
    let weather = Weather::from_payload(&captured).expect("captured payload parses");
    push_hex(
        &mut lines,
        "weather/captured-roundtrip",
        &weather.to_frame().unwrap().encode(),
    );
    push_hex(
        &mut lines,
        "weather/synthetic-3",
        &Weather {
            year: 2026,
            month: 1,
            day: 2,
            hour: 3,
            minute: 4,
            samples: vec![WeatherSample { value: 1, icon: 2 }; 3],
        }
        .to_frame()
        .unwrap()
        .encode(),
    );

    // ---- screen / clock / volume -------------------------------------------
    for (name, state) in [
        ("screen/off", ScreenState::Off),
        ("screen/on", ScreenState::On),
        ("screen/query", ScreenState::Query),
    ] {
        push_hex(&mut lines, name, &device::screen_frame(state).encode());
    }
    push_hex(
        &mut lines,
        "clock/read-id",
        &device::read_clock_id_frame().encode(),
    );
    push_hex(
        &mut lines,
        "clock/device-info",
        &device::device_info_frame().encode(),
    );
    push_hex(
        &mut lines,
        "clock/hot-pause",
        &device::hot_pause_frame().encode(),
    );
    push_hex(
        &mut lines,
        "volume/read",
        &device::read_volume_frame().encode(),
    );
    push_hex(
        &mut lines,
        "volume/set-0",
        &device::set_volume_frame(0).unwrap().encode(),
    );
    push_hex(&mut lines, "volume/mute", &device::mute_frame().encode());
    let server_file = divoom_core::ServerFile::new(b"hello".to_vec(), b"id".to_vec());
    push_hex(
        &mut lines,
        "server-file/start",
        &server_file.start_frame().encode(),
    );
    push_hex(
        &mut lines,
        "server-file/chunk-0",
        &server_file.chunk_frames()[0].encode(),
    );
    push_hex(&mut lines, "mixer/on", &device::mixer_frame(true).encode());
    push_hex(
        &mut lines,
        "mixer/off",
        &device::mixer_frame(false).encode(),
    );
    push_hex(
        &mut lines,
        "games/enter",
        &device::game_list_frame(true).encode(),
    );
    push_hex(
        &mut lines,
        "games/leave",
        &device::game_list_frame(false).encode(),
    );

    // ---- display file (needs zstd) -----------------------------------------
    let panel = Panel::MINITOO;
    let raw = std::fs::read(dir.join("frame.rgb")).expect("frame.rgb exists");
    panel
        .check_frame(0, &raw)
        .expect("frame.rgb matches the panel");
    let display =
        DisplayFile::build(&[&raw], 2000, panel, &ZstdCompressor::default()).expect("builds");
    push_hex(&mut lines, "display/header", display.header());
    push_hex(&mut lines, "display/start", &display.start_frame().encode());
    push_hex(
        &mut lines,
        "display/pre-start",
        &DisplayFile::pre_start_frame().encode(),
    );
    for (index, chunk) in display.chunk_frames().iter().enumerate() {
        push_hex(
            &mut lines,
            &format!("display/chunk/{index}"),
            &chunk.encode(),
        );
    }
    lines.push(format!(
        "display/chunk-count\thex\t{:02x}",
        display.chunk_frames().len()
    ));

    // ---- album photo -------------------------------------------------------
    let jpeg = std::fs::read(dir.join("photo.jpg")).expect("photo.jpg exists");
    let photo = PhotoFile::new(&jpeg, 2000, panel).expect("valid jpeg");
    push_hex(&mut lines, "photo/header", photo.header());
    push_hex(
        &mut lines,
        "photo/preamble",
        &photo.preamble_frame().encode(),
    );
    for (index, chunk) in photo.chunk_frames().iter().enumerate() {
        push_hex(&mut lines, &format!("photo/chunk/{index}"), &chunk.encode());
    }
    lines.push(format!(
        "photo/chunk-count\thex\t{:02x}",
        photo.chunk_frames().len()
    ));

    // ---- JSON commands -----------------------------------------------------
    push_json(
        &mut lines,
        "json/sysconf",
        SysConf::default().to_json().unwrap(),
    );
    push_json(
        &mut lines,
        "json/timeplan/item-clock",
        TimePlanItem::clock(1084, 32_400, 34_200)
            .every_day()
            .to_json()
            .unwrap(),
    );
    push_json(
        &mut lines,
        "json/timeplan/listcount",
        TimePlanItem::list_count_json(2, 3_297_600, 1_796_970_113),
    );
    push_json(
        &mut lines,
        "json/timeplan/close",
        TimePlanItem::close_json(),
    );
    push_json(
        &mut lines,
        "json/alarm",
        Alarm {
            alarm_id: 4_067_382,
            name: "Time".into(),
            time: 1_797_033_600,
            enabled: true,
            early_flag: 1,
            color: "/38A".into(),
            image_file_id: "group1/M00/13/EC/x.jpg".into(),
            lcd_image_array: Default::default(),
            music_info: String::new(),
            record_file_id: String::new(),
            repeat: [0, 1, 0, 0, 0, 1, 0],
            sound_fm: 87.5,
            sound_system: 8,
            sound_type: 0,
            update_time: 1_709_714_106,
            volume: 50,
        }
        .to_json()
        .unwrap(),
    );
    push_json(
        &mut lines,
        "json/clock-list",
        device::register_clock_list_json(&device::KNOWN_CLOCK_IDS),
    );
    push_json(
        &mut lines,
        "json/select-clock",
        device::select_clock_json(996),
    );

    // Keep Command/Ext referenced so the example fails loudly if they move.
    debug_assert_eq!(Command::Ext.as_u8(), 0xBD);
    debug_assert_eq!(Ext::ScreenCtrl.as_u8(), 0x2F);

    lines.sort();
    for line in lines {
        println!("{line}");
    }
}

fn hex_decode(text: &str) -> Vec<u8> {
    let cleaned: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    (0..cleaned.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&cleaned[i..i + 2], 16).expect("valid hex"))
        .collect()
}

//! macOS command-line client for the Divoom MiniToo.
//!
//! This is the first real consumer of `divoom-core`: it supplies a concrete
//! `Transport` (RFCOMM via `scripts/spp_bridge.swift`) and drives the protocol
//! through [`Session`]. Nothing here re-implements frame encoding — if this
//! binary misbehaves, the bug is in the core or the bridge, never in a second
//! copy of the protocol.
//!
//! ```text
//! minitoo smoke            # hardware self-check: mute, read back, restore clock
//! minitoo mute             # hard mute, verified by 0x09 read-back
//! minitoo volume           # read 0x09
//! minitoo lyric-config     # read Lyric/GetConfig
//! minitoo restore-clock    # leave slideshow/lyric mode, show a clock face
//! ```

mod bridge;
mod mascot;
mod monitor;
mod remote;
mod sampler;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bridge::BridgeTransport;
use divoom_core::device;
use divoom_core::session::Session;
use divoom_core::tools::Tool;
use divoom_core::ScreenState;

static MASCOT_STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_mascot_signal(_: i32) {
    MASCOT_STOP.store(true, Ordering::SeqCst);
}

const DEFAULT_ADDRESS: &str = "b1-21-81-3e-da-a2";
const REPLY_TIMEOUT: Duration = Duration::from_secs(4);

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("smoke");
    let target = std::env::var("DIVOOM_ADDRESS").unwrap_or_else(|_| DEFAULT_ADDRESS.to_string());

    if matches!(command, "-h" | "--help" | "help") {
        println!("{}", HELP);
        return;
    }

    if command == "mascot-preview" {
        // Draw the mascot locally as BMPs: art review without the device.
        let out = std::env::var("OUT").unwrap_or_else(|_| "/tmp/mascot".to_string());
        // Overrides let each mood be reviewed without waiting for the clock.
        let env_u32 = |key: &str, fallback: u32| {
            std::env::var(key)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(fallback)
        };
        let snap = mascot::Snapshot {
            hour: env_u32("MASCOT_HOUR", hour_now()),
            minute: env_u32("MASCOT_MINUTE", minute_now()),
            cpu: std::env::var("MASCOT_CPU")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.62),
            battery: Some(env_u32("MASCOT_BATTERY", 82) as u8),
            charging: std::env::var("MASCOT_CHARGING").is_ok_and(|v| v == "1"),
            weekday: "FR",
            day: env_u32("MASCOT_DAY", 12),
        };
        let paths = mascot::write_preview_dir(Path::new(&out), &snap).expect("write previews");
        println!(
            "mood={:?} wrote {} frames to {out}",
            snap.mood(),
            paths.len()
        );
        return;
    }

    if command == "render-test" {
        // Render the three pages locally and dump raw RGB for inspection.
        // No device connection needed — proves the layout is correct before
        // blaming the transport for what is on the panel.
        let out = std::env::var("OUT").unwrap_or_else(|_| "/tmp/monitor".to_string());
        std::fs::create_dir_all(&out).expect("mkdir");
        monitor::render_test_pages(&out);
        println!("wrote {out}/page{{0,1,2}}.rgb (160x128 RGB888)");
        return;
    }

    let bridge = match bridge_path() {
        Ok(path) => path,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };

    println!("connecting to {target} via {}", bridge.display());
    if command == "monitor" {
        if let Err(e) = monitor::run(&bridge, &target, REPLY_TIMEOUT) {
            eprintln!("failed: {e}");
            std::process::exit(1);
        }
        return;
    }
    let transport = match BridgeTransport::connect(&bridge, &target, Some(1)) {
        Ok(transport) => transport,
        Err(e) => {
            eprintln!("connect failed: {e}");
            eprintln!("hint: `blueutil --power 1` and make sure the phone is disconnected");
            std::process::exit(1);
        }
    };
    let info = transport.info().clone();
    println!(
        "ready: mtu={} channel={} name={:?} address={}",
        info.mtu, info.channel, info.name, info.address
    );

    let mut session = Session::new(transport);
    let result = match command {
        "smoke" => smoke(&mut session),
        "status" => status_json(&mut session),
        "mute" => mute(&mut session),
        "volume" => volume(&mut session),
        "brightness" => brightness(&mut session, args.get(1).map(String::as_str)),
        "screen" => screen(&mut session, args.get(1).map(String::as_str)),
        "clock" => select_clock(&mut session, args.get(1).map(String::as_str)),
        "lyric-config" => lyric_config(&mut session),
        "restore-clock" => restore_clock(&mut session, device::DEFAULT_CLOCK_ID),
        "stop-tools" => stop_tools(&mut session),
        "mixer" => toggle_display(&mut session, "mixer", args.get(1).map(String::as_str)),
        "games" => toggle_display(&mut session, "game list", args.get(1).map(String::as_str)),
        "custom-face" => custom_face(&mut session, &args[1..]),
        "custom-animation" => custom_animation(&mut session, &args[1..]),
        "mascot" => mascot_run(&mut session, args.get(1).map(String::as_str)),
        "raw" => raw(&mut session, &args[1..]),
        other => {
            eprintln!("unknown command {other:?}\n\n{HELP}");
            session.close();
            std::process::exit(2);
        }
    };

    let shutdown = session.transport_mut().finish();
    if let Err(e) = result.and(shutdown) {
        eprintln!("failed: {e}");
        std::process::exit(1);
    }
}

const HELP: &str = "\
minitoo — macOS client for Divoom MiniToo (divoom-core over RFCOMM)

commands:
  smoke           hardware self-check: mute + verify, screen query, clock info, restore clock
  status          query volume, brightness and screen state as one JSON line
  mute            hard mute (0x08 00) and verify via 0x09 read-back
  volume          read the main volume level (0x09)
  brightness [N]  read brightness (0x31) or set it (0..100 via Channel/SetBrightness)
  screen on|off|status
                  turn the panel on/off or query screen power state (BD 2F)
  clock [ID]      switch to clock face ID (default 996; registers clock list first)
  lyric-config    read Lyric/GetConfig (the device answers this one)
  restore-clock   leave slideshow/lyric mode and show the flip clock
  stop-tools      send 0x72 [tool,0] to every slot and report the acks
  mixer on|off    switch the sound-reactive mixer display (0x6A, not acknowledged)
  games on|off    enter/leave the game list (0xA0, acknowledged with empty data)
  monitor         push hardware stats to the panel (Mac/Wuying/Phone pages)
                  auto-reconnects; Ctrl-C stops and restores the clock face
  custom-face N   write a test pattern into legacy custom slot N (0x8C)
  mascot [secs|forever]
                  push the animated mascot page (0 or forever runs until Ctrl-C)
  mascot-preview  draw the mascot locally as BMPs (no device)
  custom-animation [CLOCK_ID] [FILE_ID]
                  write our own 64x64 animation into a custom-animation slot
                  without Divoom's server: Channel/SetCustom -> BD 30 -> 0xBE
                  (default CLOCK_ID 984 = custom animation 1)
  raw CMD [PAYLOAD]
                  send one raw frame, hex without 0x (e.g. `raw 6a 000001`)

environment:
  DIVOOM_ADDRESS  Bluetooth address or name (default: b1-21-81-3e-da-a2)
  DIVOOM_BRIDGE   explicit path to the compiled spp_bridge binary";

/// Locate the compiled RFCOMM bridge.
///
/// Checks `DIVOOM_BRIDGE`, then sibling/bundle paths next to the running binary
/// (so `Undivoom.app` can bundle both binaries self-contained), then the repo's
/// `scripts/bin/spp_bridge`.
fn bridge_path() -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;
    let executable = |path: &Path| {
        path.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if let Ok(explicit) = std::env::var("DIVOOM_BRIDGE") {
        let p = PathBuf::from(explicit);
        if executable(&p) {
            return Ok(p);
        }
        return Err(format!(
            "DIVOOM_BRIDGE is missing or not executable: {}",
            p.display()
        ));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                dir.join("spp_bridge"),
                dir.join("../Resources/spp_bridge"),
                dir.join("../Resources/bin/spp_bridge"),
            ] {
                if executable(&candidate) {
                    return Ok(candidate);
                }
            }
        }
    }
    let root = project_root()?;
    let compiled = root.join("scripts/bin/spp_bridge");
    if executable(&compiled) {
        return Ok(compiled);
    }
    Err(format!(
        "{} is missing or not executable; run `python3 scripts/minitoo.py build-bridge` from the repo root or rebuild the app",
        compiled.display()
    ))
}

fn project_root() -> Result<PathBuf, String> {
    // CARGO_MANIFEST_DIR is crates/minitoo-cli, so the workspace root is two up.
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .ok_or_else(|| "cannot locate the workspace root".to_string())
}

/// Query mapped tool slots and stop only those currently active.
///
/// Sending `0x72` blindly to an idle countdown slot opens the `01:00`
/// countdown UI on MiniToo and blocks clock switching.
fn stop_tools(session: &mut Session<BridgeTransport>) -> divoom_core::Result<()> {
    let stopped = session.stop_active_tools(REPLY_TIMEOUT)?;
    if stopped.is_empty() {
        println!("all tools already stopped");
    } else {
        println!("stopped active tools: {stopped:?}");
    }
    Ok(())
}

/// Toggle one of the two panel modes that are not tools (`0x6A` / `0xA0`).
///
/// Both are display switches with no state read-back, so the only confirmation
/// is a human looking at the panel. `0x6A` is not even acknowledged.
fn toggle_display(
    session: &mut Session<BridgeTransport>,
    what: &str,
    state: Option<&str>,
) -> divoom_core::Result<()> {
    let on = match state {
        Some("on") => true,
        Some("off") => false,
        Some(other) => {
            return Err(divoom_core::Error::Transport(format!(
                "expected `on` or `off`, got {other:?}"
            )))
        }
        None => {
            return Err(divoom_core::Error::Transport(format!(
                "usage: {what} on|off  (the device has no read-back, so be explicit)"
            )))
        }
    };

    let frame = if what == "mixer" {
        device::mixer_frame(on)
    } else {
        device::game_list_frame(on)
    };
    println!("-> {}", hex(&frame.encode()));
    session.send(&frame)?;

    // 0x6A is silently ignored; 0xA0 acks with empty data. Do not treat the
    // missing ack as a failure.
    match session.wait_for(Duration::from_secs(2), |f| {
        f.as_ack().is_some_and(|a| a.acked_cmd == frame.cmd)
    }) {
        Ok(reply) => println!("<- acknowledged: {reply:?}"),
        Err(divoom_core::Error::Timeout(_)) => {
            println!("<- (no acknowledgement, expected for 0x6A)")
        }
        Err(e) => return Err(e),
    }
    println!("   sent; the visible result needs a human to confirm");
    Ok(())
}

/// Write a test pattern into a custom clock-face slot and switch to it.
///
/// Uses 0x8C (modern custom-slot write) with the same blob format as 0x8B,
/// then `BD 17 <slot>` to make the device show that slot.
/// Write our own animation into a custom-animation slot, without Divoom's server.
///
/// Captured App path: `Channel/SetCustom` -> `BD 30 <FileId>` -> the App downloads
/// that file and sends it back with `0xBE`. The device only needs *some* bytes in
/// its 64x64 display-file format, so the download can be skipped entirely.
fn custom_animation(
    session: &mut Session<BridgeTransport>,
    args: &[String],
) -> divoom_core::Result<()> {
    use divoom_core::display::{DisplayFile, ZstdCompressor};
    use divoom_core::panel::Panel;
    use divoom_core::render::{Color, Framebuffer};

    let clock_id: u32 = args
        .first()
        .and_then(|s| s.parse().ok())
        .unwrap_or(device::CUSTOM_ANIMATION_SLOT_1);
    let file_id = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| "minitoo-local-animation".to_string());
    // Optional third argument: send a prebuilt display file instead of generating
    // one. Used to replay bytes captured from the App verbatim.
    let prebuilt = args.get(2).map(std::path::PathBuf::from);

    let (width, height) = device::CUSTOM_ANIMATION_PANEL;
    let panel = Panel::new(width, height)?;

    if let Some(path) = prebuilt {
        let bytes = std::fs::read(&path).map_err(|e| {
            divoom_core::Error::Transport(format!("cannot read {}: {e}", path.display()))
        })?;
        println!(
            "using prebuilt file {} ({} bytes)",
            path.display(),
            bytes.len()
        );
        return write_custom_animation(session, clock_id, &file_id, bytes);
    }

    // Four frames, each with a different background colour, a magenta border
    // and a white block in a different corner. Whatever the device does with a
    // 64x64 slot (scale, centre, or leave small), all three cues stay visible.
    const BACKGROUNDS: [Color; 4] = [
        Color(140, 0, 0),
        Color(0, 110, 40),
        Color(0, 40, 150),
        Color(150, 110, 0),
    ];
    let mut frames = Vec::new();
    for index in 0..4u32 {
        let mut fb = Framebuffer::new(panel);
        fb.fill(BACKGROUNDS[index as usize]);
        let (w, h) = (width as i32, height as i32);
        fb.fill_rect(0, 0, w, 1, Color::MAGENTA);
        fb.fill_rect(0, h - 1, w, 1, Color::MAGENTA);
        fb.fill_rect(0, 0, 1, h, Color::MAGENTA);
        fb.fill_rect(w - 1, 0, 1, h, Color::MAGENTA);
        let (x, y) = match index {
            0 => (4, 20),
            1 => (w - 20, 20),
            2 => (w - 20, h - 24),
            _ => (4, h - 24),
        };
        fb.fill_rect(x, y, 16, 16, Color::WHITE);
        fb.draw_text(6, 6, &format!("F{}/4", index + 1), Color::WHITE);
        frames.push(fb.into_bytes());
    }
    let refs: Vec<&[u8]> = frames.iter().map(Vec::as_slice).collect();
    let display = DisplayFile::build(&refs, 400, panel, &ZstdCompressor::with_level(3))?;
    println!(
        "built {}x{} animation: {} frames, {} bytes",
        width,
        height,
        frames.len(),
        display.as_bytes().len()
    );

    write_custom_animation(session, clock_id, &file_id, display.as_bytes().to_vec())
}

/// Send `bytes` as the custom-animation file the device asked for.
fn write_custom_animation(
    session: &mut Session<BridgeTransport>,
    clock_id: u32,
    file_id: &str,
    bytes: Vec<u8>,
) -> divoom_core::Result<()> {
    use divoom_core::display::ServerFile;

    // The App sends the CustomId the server assigned when the item was created,
    // but the device does not validate it: verified on hardware that a fabricated
    // id creates a new gallery page. Derive a stable id from the file id so that
    // writing the same animation twice updates one page instead of adding more.
    let custom_id: u32 = std::env::var("DIVOOM_CUSTOM_ID")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| divoom_core::device::local_custom_id(file_id));
    println!("CustomId={custom_id}");
    let request = device::set_custom_json(clock_id, custom_id, file_id, 0);
    println!("-> Channel/SetCustom ClockId={clock_id} FileId={file_id}");
    let requested = session.request_zstd_file(&request, Duration::from_secs(5))?;
    println!(
        "device asked for {:?}; sending our own bytes instead of downloading",
        String::from_utf8_lossy(&requested)
    );

    let report =
        session.send_server_file(&ServerFile::new(bytes, requested), Duration::from_secs(10))?;
    println!(
        "sent: {} chunks, {} writes, {} retransmits",
        report.chunks,
        report.writes,
        report.retransmits.len()
    );

    // The face does not start cycling on its own: the App also sends the gallery
    // time, and the device must already know `clock_id` (it answers
    // `Channel/DeviceGetMyClock` on connect with the custom slot prepended).
    let gallery_seconds: u32 = std::env::var("DIVOOM_GALLERY_SECS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(5);
    println!("Channel/SetCustomGalleryTime SingleGalleryTime={gallery_seconds}");
    session.send_json(&device::set_custom_gallery_time_json(
        clock_id,
        custom_id,
        gallery_seconds,
        0,
    ))?;

    println!("registering clock list and selecting clock {clock_id}...");
    session.recover_clock(
        clock_id,
        true,
        &device::KNOWN_CLOCK_IDS,
        Duration::from_secs(5),
    )?;
    println!("done; the visible result needs a human to confirm");
    Ok(())
}

fn custom_face(session: &mut Session<BridgeTransport>, args: &[String]) -> divoom_core::Result<()> {
    use divoom_core::display::{CustomFaceFile, DisplayFile, ZstdCompressor};
    use divoom_core::panel::Panel;
    use divoom_core::render::{Color, Framebuffer};

    let slot: u8 = args
        .first()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| divoom_core::Error::Transport("usage: custom-face <slot 0-9>".into()))?;

    // Draw a recognisable pattern: slot number in large digits + coloured band.
    let panel = Panel::MINITOO;
    let mut fb = Framebuffer::new(panel);
    fb.fill(Color::BLACK);
    fb.fill_rect(0, 0, 160, 20, Color(0, 60, 120));
    fb.draw_text(8, 6, &format!("CUSTOM SLOT {}", slot), Color::WHITE);
    // Big slot digit in the middle.
    fb.draw_text(64, 50, &format!("{}", slot), Color::YELLOW);
    fb.draw_bar(8, 90, 144, 12, (slot as f32 + 1.0) / 10.0, Color::GREEN);

    let raw = fb.into_bytes();
    let display = DisplayFile::build(&[&raw], 1000, panel, &ZstdCompressor::with_level(3))?;
    let face = CustomFaceFile::new(display, slot);

    println!("writing custom slot {}...", slot);
    let report = session.send_custom_face(&face, Duration::from_secs(10))?;
    println!(
        "sent: {} chunks, {} writes, {} retransmits",
        report.chunks,
        report.writes,
        report.retransmits.len()
    );

    // Switch the device to that slot: BD 17 <slot> (USE_USER_DEFINE_INDEX).
    let select = divoom_core::Frame::new(0xBD, vec![0x17, slot]);
    println!("selecting slot {} (BD 17 {:02x})", slot, slot);
    session.send(&select)?;
    println!("sent; the visible result needs a human to confirm");
    Ok(())
}

/// Send a single frame and print whatever comes back.
///
/// This exists to probe commands that are not wrapped by the core yet (the
/// analysis of new commands starts here, and gets promoted into the core once
/// the semantics are confirmed).
fn raw(session: &mut Session<BridgeTransport>, args: &[String]) -> divoom_core::Result<()> {
    let Some(cmd_text) = args.first() else {
        return Err(divoom_core::Error::Transport(
            "usage: raw CMD [PAYLOAD]  (hex, no 0x prefix)".into(),
        ));
    };
    let cmd = u8::from_str_radix(cmd_text.trim_start_matches("0x"), 16)
        .map_err(|_| divoom_core::Error::Transport(format!("bad command {cmd_text:?}")))?;
    let payload = match args.get(1) {
        Some(hex) => decode_hex(hex)
            .ok_or_else(|| divoom_core::Error::Transport(format!("bad payload {hex:?}")))?,
        None => Vec::new(),
    };

    let frame = divoom_core::Frame::new(cmd, payload);
    println!("-> {}", hex(&frame.encode()));
    session.send(&frame)?;

    // Give the device a moment; not every command is acknowledged.
    let reply = session.wait_for(REPLY_TIMEOUT, |f| f.as_ack().is_some());
    match reply {
        Ok(frame) => match frame.as_ack() {
            Some(ack) => println!(
                "<- ack cmd=0x{:02x} status=0x{:02x} data={:02x?}",
                ack.acked_cmd, ack.status, ack.data
            ),
            None => println!("<- {frame:?}"),
        },
        Err(divoom_core::Error::Timeout(_)) => println!("<- (no acknowledgement)"),
        Err(e) => return Err(e),
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if text.len() % 2 != 0 {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

/// Mute, then prove the device is silent before anything else happens.
fn mute(session: &mut Session<BridgeTransport>) -> divoom_core::Result<()> {
    let silent = session.mute(REPLY_TIMEOUT)?;
    if silent {
        println!("MUTED (0x09 -> 00)");
        Ok(())
    } else {
        let level = session.volume(REPLY_TIMEOUT).unwrap_or(0xFF);
        Err(divoom_core::Error::UnexpectedReply(format!(
            "device still at volume {level}; do not assume silence"
        )))
    }
}

fn volume(session: &mut Session<BridgeTransport>) -> divoom_core::Result<()> {
    let level = session.volume(REPLY_TIMEOUT)?;
    let state = if level == 0 { "silent" } else { "audible" };
    println!("volume = {level} / {} ({state})", device::MAX_VOLUME_LEVEL);
    Ok(())
}

fn query_screen_on(session: &mut Session<BridgeTransport>) -> divoom_core::Result<bool> {
    let ack = session.request(&device::screen_frame(ScreenState::Query), REPLY_TIMEOUT)?;
    match ack.data.as_slice() {
        [0x2F, state] => Ok(*state != 0),
        other => Err(divoom_core::Error::UnexpectedReply(format!(
            "screen query returned {other:02x?}"
        ))),
    }
}

fn query_brightness(session: &mut Session<BridgeTransport>) -> divoom_core::Result<u8> {
    let ack = session.request(&device::read_brightness_frame(), REPLY_TIMEOUT)?;
    device::parse_brightness(&ack.data)
}

fn status_json(session: &mut Session<BridgeTransport>) -> divoom_core::Result<()> {
    let volume = session.volume(REPLY_TIMEOUT)?;
    let brightness = query_brightness(session)?;
    let screen_on = query_screen_on(session)?;
    let payload = serde_json::json!({
        "volume": volume,
        "max_volume": device::MAX_VOLUME_LEVEL,
        "muted": volume == 0,
        "brightness": brightness,
        "screen": if screen_on { "on" } else { "off" },
    });
    println!("STATUS_JSON {payload}");
    Ok(())
}

fn brightness(
    session: &mut Session<BridgeTransport>,
    value: Option<&str>,
) -> divoom_core::Result<()> {
    match value {
        None => {
            let level = query_brightness(session)?;
            println!("brightness = {level}%");
            Ok(())
        }
        Some(raw) => {
            let level: u8 = raw.parse().map_err(|_| {
                divoom_core::Error::UnexpectedReply(format!(
                    "expected brightness 0..100, got {raw:?}"
                ))
            })?;
            let json = device::set_brightness_json(level)?;
            session.send_json(&json)?;
            // Give firmware a beat to apply the new brightness before 0x31 read-back.
            std::thread::sleep(Duration::from_millis(150));
            let actual = query_brightness(session).unwrap_or(level);
            println!("brightness = {actual}%");
            Ok(())
        }
    }
}

fn screen(session: &mut Session<BridgeTransport>, arg: Option<&str>) -> divoom_core::Result<()> {
    match arg.unwrap_or("status") {
        "on" => {
            session.send(&device::screen_frame(ScreenState::On))?;
            println!("screen = on");
            Ok(())
        }
        "off" => {
            session.send(&device::screen_frame(ScreenState::Off))?;
            println!("screen = off");
            Ok(())
        }
        "status" => {
            let on = query_screen_on(session)?;
            println!("screen = {}", if on { "on" } else { "off" });
            Ok(())
        }
        other => Err(divoom_core::Error::UnexpectedReply(format!(
            "expected on|off|status, got {other:?}"
        ))),
    }
}

fn select_clock(
    session: &mut Session<BridgeTransport>,
    arg: Option<&str>,
) -> divoom_core::Result<()> {
    let clock_id: u32 = match arg {
        Some(raw) => raw.parse().map_err(|_| {
            divoom_core::Error::UnexpectedReply(format!("invalid clock id {raw:?}"))
        })?,
        None => device::DEFAULT_CLOCK_ID,
    };
    restore_clock(session, clock_id)
}

/// Ask for `Lyric/GetConfig` and return the device's answer.
///
/// This is one of only two JSON queries the MiniToo firmware answers, and the
/// reply is a `0x01` frame whose payload is the config itself, so the answer has
/// to be read with a predicate rather than as a plain acknowledgement.
fn read_lyric_config(
    session: &mut Session<BridgeTransport>,
) -> divoom_core::Result<serde_json::Value> {
    session.send_json(&serde_json::json!({"Command": "Lyric/GetConfig"}))?;
    let frame = session.wait_for(REPLY_TIMEOUT, |f| {
        f.json()
            .and_then(|v| v.get("Command").cloned())
            .is_some_and(|c| c == "Lyric/GetConfig")
    })?;
    frame.json().ok_or_else(|| {
        divoom_core::Error::UnexpectedReply("Lyric/GetConfig returned non-JSON".into())
    })
}

fn lyric_config(session: &mut Session<BridgeTransport>) -> divoom_core::Result<()> {
    let value = read_lyric_config(session)?;
    println!(
        "Background={} TextEffect={}",
        value.get("Background").unwrap_or(&serde_json::Value::Null),
        value.get("TextEffect").unwrap_or(&serde_json::Value::Null)
    );
    Ok(())
}

fn restore_clock(session: &mut Session<BridgeTransport>, clock_id: u32) -> divoom_core::Result<()> {
    // Switching clocks should not visit tool pages or rewrite brightness.
    session.recover_clock(clock_id, true, &device::KNOWN_CLOCK_IDS, REPLY_TIMEOUT)?;
    println!("queued: 0x9F + clock list + SetClockSelectId({clock_id})");
    Ok(())
}

/// Hardware self-check that exercises every layer the core is responsible for.
///
/// It never touches anything audible, destructive, or unverified: the only
/// writes are the mute (which only ever lowers volume) and the clock recovery
/// sequence the App itself uses on connect.
fn smoke(session: &mut Session<BridgeTransport>) -> divoom_core::Result<()> {
    println!("\n1. mute and verify");
    let silent = session.mute(REPLY_TIMEOUT)?;
    if !silent {
        return Err(divoom_core::Error::UnexpectedReply(
            "volume read-back is not zero".into(),
        ));
    }
    println!("   ok: 0x09 -> 00");

    println!("2. read volume");
    let level = session.volume(REPLY_TIMEOUT)?;
    println!("   ok: volume = {level}");

    println!("3. query screen state (BD 2F 02)");
    let ack = session.request(&device::screen_frame(ScreenState::Query), REPLY_TIMEOUT)?;
    // The reply is [0x2F, state]; anything else means we misread the frame.
    match ack.data.as_slice() {
        [0x2F, state] => println!("   ok: screen {}", if *state == 0 { "off" } else { "on" }),
        other => {
            return Err(divoom_core::Error::UnexpectedReply(format!(
                "screen query returned {other:02x?}"
            )))
        }
    }

    println!("4. read tool state (0x71) — proves a second command family works");
    for tool in Tool::ALL {
        let state = session.tool_state(tool, REPLY_TIMEOUT)?;
        println!("   tool {}: {state:?}", tool.as_u8());
    }

    println!("5. read Lyric/GetConfig (device does answer this JSON query)");
    let lyric = read_lyric_config(session)?;
    println!("   ok: {lyric}");

    println!("6. restore the clock face");
    restore_clock(session, device::DEFAULT_CLOCK_ID)?;
    println!("   sent (visible result needs a human: the panel has no read-back)");

    println!("\nsmoke passed: transport, framing, ACK matching, mute verification,");
    println!("byte commands, JSON commands, and clock recovery all worked.");
    Ok(())
}

/// Local hour, via libc so the mascot follows the same clock as the monitor.
fn hour_now() -> u32 {
    local_time_field(|tm| tm.tm_hour)
}

fn minute_now() -> u32 {
    local_time_field(|tm| tm.tm_min)
}

fn local_time_field(pick: impl Fn(&libc::tm) -> i32) -> u32 {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        pick(&tm).max(0) as u32
    }
}

/// Weekday as two ASCII letters, for the header.
fn weekday_now() -> &'static str {
    const NAMES: [&str; 7] = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];
    let idx = unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm.tm_wday.clamp(0, 6) as usize
    };
    NAMES[idx]
}

fn day_now() -> u32 {
    local_time_field(|tm| tm.tm_mday)
}

/// Push the animated mascot chase driven by the independent cat and mouse
/// controllers, streaming fresh simulation batches while the session runs.
fn mascot_run(
    session: &mut Session<BridgeTransport>,
    seconds: Option<&str>,
) -> divoom_core::Result<()> {
    use divoom_core::display::{DisplayFile, ZstdCompressor};
    use divoom_core::panel::Panel;
    use std::time::{SystemTime, UNIX_EPOCH};

    MASCOT_STOP.store(false, Ordering::SeqCst);
    unsafe {
        libc::signal(
            libc::SIGINT,
            on_mascot_signal as *const () as libc::sighandler_t,
        );
        libc::signal(
            libc::SIGTERM,
            on_mascot_signal as *const () as libc::sighandler_t,
        );
    }

    let total: Option<u64> = match seconds {
        Some("forever") | Some("0") => None,
        Some(s) => Some(s.parse().unwrap_or(16)),
        None => Some(16),
    };
    let panel = Panel::MINITOO;
    let compressor = ZstdCompressor::with_level(3);
    let mut sampler = sampler::Sampler::new();
    let _ = sampler.sample(); // prime the CPU delta
    std::thread::sleep(Duration::from_millis(300));

    let seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(mascot::DEFAULT_SEED);
    let mut world = mascot::World::new(seed);
    let deadline = total.map(|secs| std::time::Instant::now() + Duration::from_secs(secs));

    let duration_label = match total {
        Some(secs) => format!("{secs}s total"),
        None => "continuous (Ctrl-C to stop)".to_string(),
    };
    println!(
        "mascot: live 2D chase ({} frames/batch, ~{} ms/frame, {duration_label})",
        mascot::FRAME_COUNT,
        mascot::FRAME_MS,
    );
    while !MASCOT_STOP.load(Ordering::SeqCst) {
        if let Some(end) = deadline {
            if std::time::Instant::now() >= end {
                break;
            }
        }
        let m = sampler.sample();
        let snap = mascot::Snapshot {
            hour: hour_now(),
            minute: minute_now(),
            cpu: m.cpu,
            battery: (m.battery > 0).then_some(m.battery.min(100) as u8),
            charging: !m.on_battery,
            weekday: weekday_now(),
            day: day_now(),
        };
        let frame_ms = snap.frame_ms();
        let frames = world.next_batch(&snap, mascot::FRAME_COUNT);
        let refs: Vec<&[u8]> = frames.iter().map(Vec::as_slice).collect();
        let file = DisplayFile::build(&refs, frame_ms, panel, &compressor)?;
        let report = session.send_display(&file, Duration::from_secs(6))?;
        println!(
            "mood={:?} cpu={:.0}% battery={:?} frames={} ms={} bytes={} chunks={}",
            snap.mood(),
            snap.cpu * 100.0,
            snap.battery,
            mascot::FRAME_COUNT,
            frame_ms,
            file.as_bytes().len(),
            report.chunks
        );

        // Sleep until just before the batch finishes playing on the device
        // (leaving ~400 ms headroom for the next transfer), waking every 100ms
        // so SIGINT/SIGTERM from the menu bar stops promptly.
        let batch_ms = u64::from(mascot::FRAME_COUNT) * u64::from(frame_ms);
        let mut wait = Duration::from_millis(batch_ms.saturating_sub(400));
        if let Some(end) = deadline {
            let remaining = end.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                break;
            }
            wait = wait.min(remaining);
        }
        let wake_at = std::time::Instant::now() + wait;
        while !MASCOT_STOP.load(Ordering::SeqCst) && std::time::Instant::now() < wake_at {
            let step = wake_at
                .saturating_duration_since(std::time::Instant::now())
                .min(Duration::from_millis(100));
            std::thread::sleep(step);
        }
    }

    println!("mascot finished; restoring the clock face");
    let _ = session.recover_clock(
        device::DEFAULT_CLOCK_ID,
        true,
        &device::KNOWN_CLOCK_IDS,
        REPLY_TIMEOUT,
    );
    Ok(())
}

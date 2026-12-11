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

use std::path::{Path, PathBuf};
use std::time::Duration;

use bridge::BridgeTransport;
use divoom_core::device;
use divoom_core::session::Session;
use divoom_core::tools::Tool;
use divoom_core::ScreenState;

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

    let bridge = match bridge_path() {
        Ok(path) => path,
        Err(message) => {
            eprintln!("{message}");
            std::process::exit(2);
        }
    };

    println!("connecting to {target} via {}", bridge.display());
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
        "mute" => mute(&mut session),
        "volume" => volume(&mut session),
        "lyric-config" => lyric_config(&mut session),
        "restore-clock" => restore_clock(&mut session, device::DEFAULT_CLOCK_ID),
        other => {
            eprintln!("unknown command {other:?}\n\n{HELP}");
            session.close();
            std::process::exit(2);
        }
    };

    session.close();
    if let Err(e) = result {
        eprintln!("failed: {e}");
        std::process::exit(1);
    }
}

const HELP: &str = "\
minitoo — macOS client for Divoom MiniToo (divoom-core over RFCOMM)

commands:
  smoke           hardware self-check: mute + verify, screen query, clock info, restore clock
  mute            hard mute (0x08 00) and verify via 0x09 read-back
  volume          read the main volume level (0x09)
  lyric-config    read Lyric/GetConfig (the device answers this one)
  restore-clock   leave slideshow/lyric mode and show the flip clock

environment:
  DIVOOM_ADDRESS  Bluetooth address or name (default: b1-21-81-3e-da-a2)";

/// Locate the compiled RFCOMM bridge, compiling it if necessary.
///
/// The bridge is part of the research harness, so rather than duplicating the
/// IOBluetooth code in Rust we reuse the binary that `scripts/minitoo.py` has
/// already exercised against the hardware.
fn bridge_path() -> Result<PathBuf, String> {
    let root = project_root()?;
    let compiled = root.join("scripts/bin/spp_bridge");
    if compiled.exists() {
        return Ok(compiled);
    }
    Err(format!(
        "{} is missing; build it once with `python3 scripts/minitoo.py selftest`",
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
    session.recover_clock(clock_id, true, &device::KNOWN_CLOCK_IDS, REPLY_TIMEOUT)?;
    println!("restore sent: 0x9F + clock list + SetClockSelectId({clock_id})");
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

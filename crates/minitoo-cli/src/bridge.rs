//! A real RFCOMM transport for macOS, built on `scripts/spp_bridge.swift`.
//!
//! `divoom-core` deliberately contains no IO, so the platform link lives here.
//! The bridge is a small Swift program that owns the `IOBluetooth` RFCOMM
//! channel and exposes it as line-oriented stdio:
//!
//! ```text
//! stdout: READY mtu=<n> channel=<n> name=<str> address=<str>
//! stdout: RX <hex>
//! stdout: CLOSED
//! stdin:  TX <hex>
//! ```
//!
//! Swift is used rather than an FFI wrapper because `IOBluetooth`'s RFCOMM API
//! is awkward to call directly and the bridge is already the path verified
//! against the hardware by `scripts/minitoo.py`.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use divoom_core::transport::Transport;
use divoom_core::{Error, Result};

/// What the bridge reported when the RFCOMM channel came up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BridgeInfo {
    /// Negotiated MTU in bytes.
    pub mtu: usize,
    /// RFCOMM channel number.
    pub channel: u8,
    /// Bluetooth device name.
    pub name: String,
    /// Bluetooth address.
    pub address: String,
}

/// Drives `spp_bridge` as a byte transport.
pub struct BridgeTransport {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<Vec<u8>>,
    closed: bool,
    info: BridgeInfo,
}

impl BridgeTransport {
    /// Launch the bridge and wait up to 20 seconds for `READY`.
    ///
    /// `bridge` is the path to the compiled helper, `target` the Bluetooth
    /// address or device name.
    pub fn connect(bridge: &std::path::Path, target: &str, channel: Option<u8>) -> Result<Self> {
        Self::connect_with_ready_timeout(bridge, target, channel, Duration::from_secs(20))
    }

    /// Launch the bridge and wait at most `ready_timeout` for `READY`.
    ///
    /// The monitor uses a shorter timeout on reconnect attempts: a 20 second
    /// wait per attempt makes both recovery and Ctrl-C feel stuck, because the
    /// wait happens inside `IOBluetooth` and cannot see the stop flag.
    pub fn connect_with_ready_timeout(
        bridge: &std::path::Path,
        target: &str,
        channel: Option<u8>,
        ready_timeout: Duration,
    ) -> Result<Self> {
        let mut command = Command::new(bridge);
        command.arg("--connect").arg(target);
        if let Some(channel) = channel {
            command.arg("--channel").arg(channel.to_string());
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| Error::Transport(format!("cannot start {}: {e}", bridge.display())))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| Error::Transport("bridge stdin unavailable".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| Error::Transport("bridge stdout unavailable".into()))?;

        let (tx, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            let mut announced = false;
            for line in reader.lines() {
                let Ok(line) = line else { break };
                let line = line.trim();
                if let Some(rest) = line.strip_prefix("READY ") {
                    let _ = ready_tx.send(parse_ready(rest));
                    announced = true;
                } else if let Some(hex) = line.strip_prefix("RX ") {
                    if let Some(bytes) = decode_hex(hex) {
                        if tx.send(bytes).is_err() {
                            break;
                        }
                    }
                } else if line == "CLOSED" {
                    if !announced {
                        let _ = ready_tx.send(None);
                    }
                    break;
                }
            }
            // Dropping `tx` makes `recv` return Disconnected.
        });

        let info = match ready_rx.recv_timeout(ready_timeout) {
            Ok(Some(info)) => info,
            Ok(None) => {
                let _ = child.kill();
                return Err(Error::Transport("bridge exited before READY".into()));
            }
            Err(_) => {
                let _ = child.kill();
                return Err(Error::Timeout(format!(
                    "bridge READY ({}s)",
                    ready_timeout.as_secs()
                )));
            }
        };

        Ok(Self {
            child,
            stdin,
            rx,
            closed: false,
            info,
        })
    }

    /// Connection details reported by the bridge.
    pub fn info(&self) -> &BridgeInfo {
        &self.info
    }
}

fn parse_ready(text: &str) -> Option<BridgeInfo> {
    let mut mtu = 0;
    let mut channel = 0;
    let mut name = String::new();
    let mut address = String::new();
    for field in text.split_whitespace() {
        let Some((key, value)) = field.split_once('=') else {
            continue;
        };
        match key {
            "mtu" => mtu = value.parse().unwrap_or(0),
            "channel" => channel = value.parse().unwrap_or(0),
            "name" => name = value.to_string(),
            "address" => address = value.to_string(),
            _ => {}
        }
    }
    Some(BridgeInfo {
        mtu,
        channel,
        name,
        address,
    })
}

fn decode_hex(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if text.len() % 2 != 0 || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

impl Transport for BridgeTransport {
    fn send(&mut self, bytes: &[u8]) -> Result<()> {
        if self.closed {
            return Err(Error::Transport("bridge is closed".into()));
        }
        // The bridge parses one `TX <hex>` line per write, so the frame must go
        // out as a single line; partial writes would corrupt the stream.
        let mut line = String::with_capacity(bytes.len() * 2 + 3);
        line.push_str("TX ");
        for byte in bytes {
            line.push_str(&format!("{byte:02x}"));
        }
        line.push('\n');
        self.stdin
            .write_all(line.as_bytes())
            .and_then(|()| self.stdin.flush())
            .map_err(|e| Error::Transport(format!("write to bridge failed: {e}")))
    }

    fn recv(&mut self, timeout: Duration) -> Result<Vec<u8>> {
        if self.closed {
            return Err(Error::Transport("bridge is closed".into()));
        }
        match self.rx.recv_timeout(timeout) {
            Ok(bytes) => Ok(bytes),
            // An empty chunk means "nothing yet". The session loop treats that
            // as a timeout and decides whether its deadline has passed, which
            // keeps the timeout logic in one place.
            Err(RecvTimeoutError::Timeout) => Ok(Vec::new()),
            Err(RecvTimeoutError::Disconnected) => {
                self.closed = true;
                Err(Error::Transport("bridge disconnected".into()))
            }
        }
    }

    fn close(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        let _ = self.stdin.write_all(b"QUIT\n");
        let _ = self.stdin.flush();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for BridgeTransport {
    fn drop(&mut self) {
        self.close();
    }
}

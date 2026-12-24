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
use std::time::{Duration, Instant};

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
        Self::spawn(command, ready_timeout)
    }

    fn spawn(mut command: Command, ready_timeout: Duration) -> Result<Self> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| {
                Error::Transport(format!(
                    "cannot start {}: {e}",
                    command.get_program().to_string_lossy()
                ))
            })?;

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

    /// QUIT is queued behind TX. Let Swift finish its synchronous RFCOMM writes
    /// before reaping it; flushing our pipe alone does not flush the radio.
    pub fn finish(&mut self) -> Result<()> {
        if self.closed {
            return Ok(());
        }
        self.closed = true;
        let quit = self
            .stdin
            .write_all(b"QUIT\n")
            .and_then(|()| self.stdin.flush());
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) if status.success() => {
                    return quit.map_err(|e| Error::Transport(format!("bridge QUIT failed: {e}")));
                }
                Ok(Some(status)) => {
                    return Err(Error::Transport(format!("bridge exited: {status}")))
                }
                Ok(None) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
                result => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    return Err(match result {
                        Err(e) => Error::Transport(format!("bridge wait failed: {e}")),
                        _ => Error::Timeout("bridge shutdown (2s)".into()),
                    });
                }
            }
        }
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
        let _ = self.finish();
    }
}

impl Drop for BridgeTransport {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_waits_for_last_clock_write_before_quit() {
        // Like spp_bridge, consume stdin in order and finish each write before
        // reading the next line. Clock selection has no device ACK to wait for.
        let mut command = Command::new("/bin/sh");
        let select = "013700017b22436f6d6d616e64223a224368616e6e656c2f536574436c6f636b53656c6563744964222c22436c6f636b4964223a3938347da61102";
        command.env("SELECT", select).arg("-c").arg(
            r#"
            echo 'READY mtu=666 channel=1 name=test address=test'
            read -r tx && [ "$tx" = "TX 0103009fa20002" ] || exit 1
            sleep 0.05
            read -r tx && [ "$tx" = "TX $SELECT" ] || exit 2
            read -r quit && [ "$quit" = QUIT ] || exit 3
        "#,
        );
        let mut bridge = BridgeTransport::spawn(command, Duration::from_secs(2)).unwrap();
        bridge
            .send(&divoom_core::device::hot_pause_frame().encode())
            .unwrap();
        bridge.send(&decode_hex(select).unwrap()).unwrap();
        bridge.close();
        assert!(bridge.child.try_wait().unwrap().unwrap().success());
    }
}

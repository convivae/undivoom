//! Transport-agnostic protocol core for the Divoom MiniToo.
//!
//! This crate knows how to speak the device's RFCOMM/SPP protocol and nothing
//! about how bytes reach it. A [`transport::Transport`] moves them —
//! macOS IOBluetooth, an Android `BluetoothSocket`, or a test double.
//!
//! # What is verified, and how
//!
//! Every wire layout here was derived from a real capture or a single-variable
//! experiment on hardware, then locked in with a golden test. Where a capture
//! exists, the test asserts against its exact bytes.
//!
//! # Layout
//!
//! | Module | Responsibility |
//! |---|---|
//! | [`frame`] | frame encode/decode, stream resynchronisation, acknowledgements |
//! | [`command`] | command and sub-command identifiers |
//! | [`panel`] | panel geometry (160x128) and frame-size validation |
//! | [`display`] | display files (`0x8B`), album photos (`0x8F`), chunking, retransmission |
//! | [`tools`] | stopwatch, scoreboard, noise meter, countdown (`0x71`/`0x72`) |
//! | [`schedule`] | timed plans, alarms, power schedules |
//! | [`config`] | `Sys/SetConf` — full-replace semantics |
//! | [`device`] | volume, screen, clock faces, recovery, time sync, weather |
//! | [`transport`] | the byte-channel trait and an in-memory mock |
//! | [`mock_device`] | stateful protocol simulator with fault injection |
//! | [`session`] | one connection: request/response matching and high-level operations |
//!
//! # Safety rules encoded in the API
//!
//! - **The device has its own speaker; phone-side muting does nothing.**
//!   [`Session::mute`](session::Session::mute) writes level 0 *and* verifies the
//!   read-back, returning `false` when the device is not actually silent.
//! - **Scoreboard and noise detection beep continuously.** They are flagged by
//!   [`Tool::is_noisy`](tools::Tool::is_noisy), and
//!   [`Session::stop_all_tools`](session::Session::stop_all_tools) stops every slot.
//! - **`Sys/SetConf` replaces the whole configuration.**
//!   [`SysConf::to_json`](config::SysConf::to_json) always emits all 33 fields, so
//!   a partial write cannot happen by accident.
//! - **Destructive commands are listed but never wrapped** — see
//!   [`command::forbidden`].
//!
//! # Three traps this crate exists to prevent
//!
//! 1. **Time encodings differ.** Timed plans use seconds since midnight; alarms
//!    use Unix epoch seconds. Sending one where the other belongs is accepted by
//!    the device and silently does nothing.
//! 2. **Field semantics differ within one command family.** The countdown
//!    duration is two bytes (minutes, seconds) while the scoreboard scores are
//!    u16LE, and the countdown's read-back flag is inverted.
//! 3. **The panel is 160x128, not 128x128.** Display headers carry the size
//!    divided by 16, so `rowCnt`/`colCnt` are 8 and 10.
//!
//! # Example
//!
//! ```
//! use divoom_core::frame::encode;
//! use divoom_core::session::Session;
//! use divoom_core::transport::MockTransport;
//! use std::time::Duration;
//!
//! // Build a command without a connection.
//! assert_eq!(encode(0x09, &[]), vec![0x01, 0x03, 0x00, 0x09, 0x0c, 0x00, 0x02]);
//!
//! // Or drive a session against a simulated device.
//! let mut transport = MockTransport::new();
//! transport.push_reply(&encode(0x04, &[0x09, 0x55, 0x00]));
//! let mut session = Session::new(transport);
//! assert_eq!(session.volume(Duration::from_secs(1)).unwrap(), 0);
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod command;
pub mod config;
pub mod device;
pub mod display;
pub mod error;
pub mod frame;
pub mod mock_device;
pub mod panel;
pub mod render;
pub mod schedule;
pub mod session;
pub mod tools;
pub mod transport;

pub use command::{Command, Ext, ScreenState};
pub use config::SysConf;
pub use display::{CustomFaceFile, DisplayFile, PhotoFile, ServerFile};
pub use error::{Error, Result};
pub use frame::{Ack, Frame, StreamParser};
pub use mock_device::{
    MockDevice, MockDeviceConfig, MockDisplayMode, MockFault, MockState, MockStats,
};
pub use panel::Panel;
pub use render::{Color, Framebuffer};
pub use session::Session;
pub use tools::{Tool, ToolState};
pub use transport::{MockTransport, Transport};

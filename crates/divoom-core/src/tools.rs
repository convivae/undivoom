//! Tool family: stopwatch, scoreboard, noise meter, countdown.
//!
//! Wire commands: `0x71 [type]` reads, `0x72 [type, on, ...]` writes.
//!
//! # Field semantics differ per tool — do not generalise
//!
//! This family is inconsistent in three ways, each verified on hardware:
//!
//! 1. **Countdown duration is two bytes (minutes, seconds), not a u16.** The App
//!    writes `[3, on, minutes, seconds]`.
//! 2. **Scoreboard scores really are u16LE**, unlike the countdown duration.
//! 3. **The read-back flag polarity is inverted for the countdown only**: running
//!    reads back `0` and stopped reads back `1`, while the stopwatch reports
//!    `1` for running. See [`Countdown::is_running`].
//!
//! Scoreboard and noise detection make the device **beep continuously** until told
//! to stop. Mute first (`0x08 00`) and prefer reading over starting.

use crate::command::Command;
use crate::error::{Error, Result};
use crate::frame::Frame;

/// Which tool a `0x71`/`0x72` payload addresses.
///
/// Slots 4..=7 exist on the device — querying them returns just the type byte —
/// but the App exposes no UI for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Tool {
    /// `0` — stopwatch.
    Stopwatch = 0,
    /// `1` — scoreboard. Beeps while on.
    Scoreboard = 1,
    /// `2` — noise meter. Beeps while on.
    Noise = 2,
    /// `3` — countdown.
    Countdown = 3,
    /// `4` — present on the device, unmapped in the App.
    Slot4 = 4,
    /// `5` — present on the device, unmapped in the App.
    Slot5 = 5,
    /// `6` — present on the device, unmapped in the App.
    Slot6 = 6,
    /// `7` — present on the device, unmapped in the App.
    Slot7 = 7,
}

impl Tool {
    /// Every slot the device answers for.
    pub const ALL: [Tool; 8] = [
        Tool::Stopwatch,
        Tool::Scoreboard,
        Tool::Noise,
        Tool::Countdown,
        Tool::Slot4,
        Tool::Slot5,
        Tool::Slot6,
        Tool::Slot7,
    ];

    /// The raw type byte.
    pub fn as_u8(self) -> u8 {
        self as u8
    }

    /// Parse a type byte.
    pub fn from_u8(value: u8) -> Option<Tool> {
        Tool::ALL.get(value as usize).copied()
    }

    /// Whether running this tool makes the device emit sound.
    ///
    /// These must not be started casually: the device ignores phone-side muting.
    pub fn is_noisy(self) -> bool {
        matches!(self, Tool::Scoreboard | Tool::Noise)
    }

    /// A frame that stops this tool using the exact payload shape the App sends.
    ///
    /// Scoreboard (`CmdManager.u3`) expects 6 bytes and countdown (`CmdManager.s3`)
    /// expects 4 bytes — sending a truncated 2-byte `[3, 0]` to MiniToo leaves
    /// the firmware stuck on the `01:00` countdown screen.
    pub fn stop_frame(self) -> Frame {
        let payload = match self {
            Tool::Scoreboard => vec![self.as_u8(), 0x00, 0x00, 0x00, 0x00, 0x00],
            Tool::Countdown => vec![self.as_u8(), 0x00, 0x00, 0x00],
            _ => vec![self.as_u8(), 0x00],
        };
        Frame::command(Command::SetTool, payload)
    }

    /// A frame that reads this tool's state.
    pub fn query_frame(self) -> Frame {
        Frame::command(Command::GetTool, vec![self.as_u8()])
    }
}

/// Scoreboard state, as carried by `0x71`/`0x72`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scoreboard {
    /// Whether the scoreboard is showing.
    pub on: bool,
    /// Red score.
    pub red: u16,
    /// Blue score.
    pub blue: u16,
}

impl Scoreboard {
    /// Build the `0x72` payload for this state.
    pub fn to_frame(self) -> Frame {
        Frame::command(
            Command::SetTool,
            [
                vec![Tool::Scoreboard.as_u8(), u8::from(self.on)],
                self.red.to_le_bytes().to_vec(),
                self.blue.to_le_bytes().to_vec(),
            ]
            .concat(),
        )
    }

    /// Decode a `0x71` reply payload.
    ///
    /// # Errors
    /// Returns [`Error::ShortPayload`] if fewer than 6 bytes are present.
    pub fn from_reply(data: &[u8]) -> Result<Self> {
        if data.len() < 6 {
            return Err(Error::ShortPayload {
                expected: 6,
                actual: data.len(),
            });
        }
        Ok(Scoreboard {
            on: data[1] != 0,
            red: u16::from_le_bytes([data[2], data[3]]),
            blue: u16::from_le_bytes([data[4], data[5]]),
        })
    }
}

/// Countdown state, as carried by `0x71`/`0x72`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Countdown {
    /// The `flag` byte exactly as the device reported it.
    ///
    /// Read back through [`Countdown::is_running`] rather than comparing to a
    /// literal — the polarity is inverted relative to what was written.
    pub flag: u8,
    /// Remaining minutes.
    pub minutes: u8,
    /// Remaining seconds.
    pub seconds: u8,
}

impl Countdown {
    /// Whether the countdown is running.
    ///
    /// The device reports **0 while running and 1 while stopped**, the opposite of
    /// the `on` byte accepted by `0x72`.
    pub fn is_running(&self) -> bool {
        self.flag == 0
    }

    /// Total remaining time in seconds.
    pub fn total_seconds(&self) -> u32 {
        u32::from(self.minutes) * 60 + u32::from(self.seconds)
    }

    /// Build a `0x72` frame that starts a countdown of `minutes`:`seconds`.
    ///
    /// # Errors
    /// Returns [`Error::OutOfRange`] if `minutes` exceeds 59 or `seconds` exceeds 59.
    pub fn start_frame(minutes: u8, seconds: u8) -> Result<Frame> {
        if minutes > 59 {
            return Err(Error::out_of_range("minutes", i64::from(minutes), "0..=59"));
        }
        if seconds > 59 {
            return Err(Error::out_of_range("seconds", i64::from(seconds), "0..=59"));
        }
        Ok(Frame::command(
            Command::SetTool,
            vec![Tool::Countdown.as_u8(), 0x01, minutes, seconds],
        ))
    }

    /// Decode a `0x71` reply payload.
    ///
    /// # Errors
    /// Returns [`Error::ShortPayload`] if fewer than 4 bytes are present.
    pub fn from_reply(data: &[u8]) -> Result<Self> {
        if data.len() < 4 {
            return Err(Error::ShortPayload {
                expected: 4,
                actual: data.len(),
            });
        }
        Ok(Countdown {
            flag: data[1],
            minutes: data[2],
            seconds: data[3],
        })
    }
}

/// A decoded `0x71` reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolState {
    /// Stopwatch stopped.
    StopwatchStopped,
    /// Stopwatch running. The device does **not** report elapsed time.
    StopwatchRunning,
    /// Scoreboard state.
    Scoreboard(Scoreboard),
    /// Noise meter state.
    Noise {
        /// Whether the meter is active.
        on: bool,
    },
    /// Countdown state.
    Countdown(Countdown),
    /// A slot with no state beyond its own type byte.
    Unmapped {
        /// The slot that answered.
        tool: Tool,
    },
}

impl ToolState {
    /// Whether this reply indicates the tool is currently active / running.
    pub fn is_active(&self) -> bool {
        match self {
            ToolState::StopwatchRunning => true,
            ToolState::Scoreboard(s) => s.on,
            ToolState::Noise { on } => *on,
            ToolState::Countdown(c) => c.is_running(),
            ToolState::StopwatchStopped | ToolState::Unmapped { .. } => false,
        }
    }

    /// Decode a `0x71` reply.
    ///
    /// # Errors
    /// Returns [`Error::ShortPayload`] when the payload is empty,
    /// [`Error::Malformed`] when the echoed type does not match the payload shape.
    pub fn from_reply(data: &[u8]) -> Result<Self> {
        let Some(&type_byte) = data.first() else {
            return Err(Error::ShortPayload {
                expected: 1,
                actual: 0,
            });
        };
        let Some(tool) = Tool::from_u8(type_byte) else {
            return Err(Error::Malformed("unknown tool type"));
        };
        Ok(match tool {
            Tool::Stopwatch => match data.get(1) {
                Some(0) => ToolState::StopwatchStopped,
                Some(_) => ToolState::StopwatchRunning,
                None => {
                    return Err(Error::ShortPayload {
                        expected: 2,
                        actual: data.len(),
                    })
                }
            },
            Tool::Scoreboard => ToolState::Scoreboard(Scoreboard::from_reply(data)?),
            Tool::Noise => {
                let on = data.get(1).copied().ok_or(Error::ShortPayload {
                    expected: 2,
                    actual: data.len(),
                })?;
                ToolState::Noise { on: on != 0 }
            }
            Tool::Countdown => ToolState::Countdown(Countdown::from_reply(data)?),
            other => ToolState::Unmapped { tool: other },
        })
    }
}

/// Build `0x72` frames that stop every tool slot.
///
/// Used as a safety measure: after any experiment that may have started a tool,
/// send this to guarantee nothing is left beeping.
pub fn stop_all_frames() -> Vec<Frame> {
    Tool::ALL.iter().map(|t| t.stop_frame()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopwatch_frames_match_capture() {
        // Captured: stopwatch start = `0x72 0001`, stop = `0x72 0000`.
        let start = Frame::command(Command::SetTool, vec![0x00, 0x01]);
        assert_eq!(start.payload, vec![0x00, 0x01]);
        assert_eq!(Tool::Stopwatch.stop_frame().payload, vec![0x00, 0x00]);
    }

    #[test]
    fn scoreboard_round_trips_captured_state() {
        // Captured reply: 01 00 0700 fa00 = off, red 7, blue 250.
        let state = Scoreboard::from_reply(&hex("01000700fa00")).unwrap();
        assert_eq!(
            state,
            Scoreboard {
                on: false,
                red: 7,
                blue: 250
            }
        );
        assert_eq!(state.to_frame().payload, hex("01000700fa00"));
    }

    #[test]
    fn countdown_start_uses_minutes_and_seconds() {
        // Captured: `0x72 03010100` was misread as "1 second"; it is 1 min 0 s.
        let frame = Countdown::start_frame(1, 0).unwrap();
        assert_eq!(frame.payload, hex("03010100"));

        // 1 min 30 s -> byte2 = 1, byte3 = 30 (0x1e).
        assert_eq!(
            Countdown::start_frame(1, 30).unwrap().payload,
            hex("0301011e")
        );
        // 0 min 45 s.
        assert_eq!(
            Countdown::start_frame(0, 45).unwrap().payload,
            hex("0301002d")
        );
    }

    #[test]
    fn countdown_rejects_out_of_range_fields() {
        assert!(Countdown::start_frame(60, 0).is_err());
        assert!(Countdown::start_frame(0, 60).is_err());
        assert!(Countdown::start_frame(59, 59).is_ok());
    }

    #[test]
    fn countdown_reply_flag_polarity_is_inverted() {
        // Captured: running reads 03 00 01 1b; stopped reads 03 01 00 2c.
        let running = Countdown::from_reply(&hex("0300011b")).unwrap();
        assert!(running.is_running(), "flag 0 means running");
        assert_eq!((running.minutes, running.seconds), (1, 27));
        assert_eq!(running.total_seconds(), 87);

        let stopped = Countdown::from_reply(&hex("0301002c")).unwrap();
        assert!(!stopped.is_running(), "flag 1 means stopped");
        assert_eq!(stopped.total_seconds(), 44);
    }

    #[test]
    fn stopwatch_reply_has_no_elapsed_time() {
        // Captured: 00 00 stopped, 00 01 running — only one flag byte.
        assert_eq!(
            ToolState::from_reply(&hex("0000")).unwrap(),
            ToolState::StopwatchStopped
        );
        assert_eq!(
            ToolState::from_reply(&hex("0001")).unwrap(),
            ToolState::StopwatchRunning
        );
    }

    #[test]
    fn noise_reply_decodes() {
        assert_eq!(
            ToolState::from_reply(&hex("0200")).unwrap(),
            ToolState::Noise { on: false }
        );
    }

    #[test]
    fn unmapped_slots_echo_only_their_type() {
        for slot in 4u8..=7 {
            let data = [slot];
            assert_eq!(
                ToolState::from_reply(&data).unwrap(),
                ToolState::Unmapped {
                    tool: Tool::from_u8(slot).unwrap()
                }
            );
        }
    }

    #[test]
    fn rejects_short_and_unknown_payloads() {
        assert!(ToolState::from_reply(&[]).is_err());
        assert!(
            ToolState::from_reply(&[0x00]).is_err(),
            "stopwatch needs a flag"
        );
        assert!(
            ToolState::from_reply(&[0x01, 0x00]).is_err(),
            "scoreboard needs 6 bytes"
        );
        assert!(ToolState::from_reply(&[0x63]).is_err(), "no tool type 99");
    }

    #[test]
    fn noisy_tools_are_flagged() {
        assert!(Tool::Scoreboard.is_noisy());
        assert!(Tool::Noise.is_noisy());
        assert!(!Tool::Stopwatch.is_noisy());
        assert!(!Tool::Countdown.is_noisy());
    }

    #[test]
    fn stop_all_covers_every_slot() {
        let frames = stop_all_frames();
        assert_eq!(frames.len(), 8);
        for (i, frame) in frames.iter().enumerate() {
            assert_eq!(frame.cmd, Command::SetTool.as_u8());
            let expected = match i {
                1 => vec![0x01, 0x00, 0x00, 0x00, 0x00, 0x00],
                3 => vec![0x03, 0x00, 0x00, 0x00],
                _ => vec![i as u8, 0x00],
            };
            assert_eq!(frame.payload, expected);
        }
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }
}

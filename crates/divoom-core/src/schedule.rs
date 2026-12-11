//! Scheduling: timed plans, alarms and power on/off schedules.
//!
//! # Three different time encodings — do not mix them up
//!
//! | Feature | Encoding | Example |
//! |---|---|---|
//! | [`TimePlanItem`] | **seconds since midnight** (`0..=86400`) | `32400` = 09:00 |
//! | [`Alarm`] | **Unix epoch seconds** | `1797033600` |
//! | [`PowerSlot`] | hour + minute + weekday bitmask | `09 30 22` |
//!
//! An early attempt failed precisely because epoch seconds were sent where
//! seconds-of-day were expected — the device accepted the frame and did nothing.

use crate::command::Command;
use crate::error::{Error, Result};
use crate::frame::Frame;
use serde::{Deserialize, Serialize};

/// Seconds in a day; the exclusive upper bound for a time-of-day value.
pub const SECONDS_PER_DAY: u32 = 86_400;

/// Format seconds-since-midnight as `HH:MM:SS`.
pub fn format_time_of_day(seconds: u32) -> String {
    let h = seconds / 3600 % 24;
    let m = (seconds % 3600) / 60;
    let s = seconds % 60;
    format!("{h:02}:{m:02}:{s:02}")
}

/// Parse `HH:MM` or `HH:MM:SS` into seconds since midnight.
///
/// # Errors
/// Returns [`Error::OutOfRange`] for malformed input or out-of-range fields.
pub fn parse_time_of_day(text: &str) -> Result<u32> {
    let parts: Vec<&str> = text.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return Err(Error::out_of_range("time", 0, "HH:MM or HH:MM:SS"));
    }
    let field = |name: &'static str, raw: &str, max: u32| -> Result<u32> {
        raw.parse::<u32>()
            .ok()
            .filter(|v| *v <= max)
            .ok_or_else(|| Error::out_of_range(name, raw.parse().unwrap_or(-1), "in range"))
    };
    let hours = field("hour", parts[0], 23)?;
    let minutes = field("minute", parts[1], 59)?;
    let seconds = if parts.len() == 3 {
        field("second", parts[2], 59)?
    } else {
        0
    };
    Ok(hours * 3600 + minutes * 60 + seconds)
}

/// What a plan item shows when its window is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "u8", try_from = "u8")]
pub enum PlanItemType {
    /// `0` — a clock face, selected by `clock_id`.
    Clock = 0,
    /// `1` — a stored picture, selected by `file_id`.
    Picture = 1,
    /// `6` — a popup.
    Popup = 6,
}

impl From<PlanItemType> for u8 {
    fn from(value: PlanItemType) -> u8 {
        value as u8
    }
}

impl TryFrom<u8> for PlanItemType {
    type Error = Error;
    fn try_from(value: u8) -> Result<Self> {
        match value {
            0 => Ok(PlanItemType::Clock),
            1 => Ok(PlanItemType::Picture),
            6 => Ok(PlanItemType::Popup),
            other => Err(Error::out_of_range(
                "PlanItemType",
                i64::from(other),
                "0, 1 or 6",
            )),
        }
    }
}

/// One entry in a timed plan.
///
/// Times are **seconds since midnight**, not epoch seconds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimePlanItem {
    /// Index within the plan list.
    pub list_id: u32,
    /// What to show.
    pub item_type: PlanItemType,
    /// Clock id, when `item_type` is [`PlanItemType::Clock`].
    pub clock_id: u32,
    /// Server-side file id, when `item_type` is [`PlanItemType::Picture`].
    pub file_id: String,
    /// Window start, seconds since midnight.
    pub start: u32,
    /// Window end, seconds since midnight.
    pub end: u32,
    /// Seven weekday flags. Index 0 is Sunday.
    pub cycle: [u8; 7],
    /// Whether to play a voice prompt.
    pub voice: u8,
    /// Play mode.
    pub play_mode: u8,
    /// Optional display name.
    pub name: String,
}

impl TimePlanItem {
    /// A clock item for `clock_id` active from `start` to `end`.
    pub fn clock(clock_id: u32, start: u32, end: u32) -> Self {
        TimePlanItem {
            list_id: 0,
            item_type: PlanItemType::Clock,
            clock_id,
            file_id: String::new(),
            start,
            end,
            cycle: [0; 7],
            voice: 0,
            play_mode: 0,
            name: String::new(),
        }
    }

    /// Set the weekday repeat flags. Index 0 is Sunday.
    pub fn with_cycle(mut self, cycle: [u8; 7]) -> Self {
        self.cycle = cycle;
        self
    }

    /// Mark every day active.
    pub fn every_day(mut self) -> Self {
        self.cycle = [1; 7];
        self
    }

    /// Validate the item.
    ///
    /// # Errors
    /// Returns [`Error::OutOfRange`] when a time exceeds a day or the window is
    /// inverted, and [`Error::Malformed`] when a picture item has no file id.
    pub fn validate(&self) -> Result<()> {
        for (name, value) in [("PlanItemStart", self.start), ("PlanItemEnd", self.end)] {
            if value > SECONDS_PER_DAY {
                return Err(Error::out_of_range(
                    name,
                    i64::from(value),
                    "0..=86400 (seconds since midnight)",
                ));
            }
        }
        if self.end <= self.start {
            return Err(Error::Malformed("plan window must end after it starts"));
        }
        if self.item_type == PlanItemType::Picture && self.file_id.is_empty() {
            return Err(Error::Malformed("picture plan item needs a file id"));
        }
        Ok(())
    }

    /// The `TimePlan/SendOneByOne` JSON body.
    ///
    /// # Errors
    /// Returns an error if validation fails or serialisation cannot produce JSON.
    pub fn to_json(&self) -> Result<serde_json::Value> {
        self.validate()?;
        Ok(serde_json::json!({
            "Command": "TimePlan/SendOneByOne",
            "ListId": self.list_id,
            "PlanItemType": u8::from(self.item_type),
            "PlanItemClockId": self.clock_id,
            "PlanItemFileId": self.file_id,
            "PlanItemStart": self.start,
            "PlanItemEnd": self.end,
            "PlanItemCycle": self.cycle.iter().map(|w| serde_json::json!({"Week": w})).collect::<Vec<_>>(),
            "PlanItemVoiceStatus": self.voice,
            "PlanItemPlayMode": self.play_mode,
            "PlanItemName": self.name,
        }))
    }

    /// The `TimePlan/ListCount` JSON body announcing `count` items.
    ///
    /// The device sends **no acknowledgement** for this, yet still applies the plan.
    pub fn list_count_json(count: u32, plan_id: u32, update_time: u32) -> serde_json::Value {
        serde_json::json!({
            "Command": "TimePlan/ListCount",
            "ListCount": count,
            "PlanID": plan_id,
            "TimePlanUpdateTime": update_time,
        })
    }

    /// The `TimePlan/Close` JSON body.
    pub fn close_json() -> serde_json::Value {
        serde_json::json!({"Command": "TimePlan/Close"})
    }
}

/// Weekday bitmask for [`PowerSlot`] and related commands.
///
/// Bit order follows the App's `hex2To10`: **Sunday is bit 6**, Saturday is bit 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WeekMask(u8);

impl WeekMask {
    /// No days.
    pub const NONE: WeekMask = WeekMask(0);
    /// Every day.
    pub const ALL: WeekMask = WeekMask(0b0111_1111);

    /// Build from individual day flags. Index 0 is Sunday.
    pub fn from_days(days: [bool; 7]) -> Self {
        let mut bits = 0u8;
        for (index, on) in days.iter().enumerate() {
            if *on {
                bits |= 1 << (6 - index);
            }
        }
        WeekMask(bits)
    }

    /// The raw byte.
    pub fn as_u8(self) -> u8 {
        self.0
    }

    /// Day flags, index 0 being Sunday.
    pub fn days(self) -> [bool; 7] {
        let mut out = [false; 7];
        for (index, slot) in out.iter_mut().enumerate() {
            *slot = self.0 & (1 << (6 - index)) != 0;
        }
        out
    }

    /// Whether a day is set. Index 0 is Sunday.
    pub fn is_set(self, index: usize) -> bool {
        index < 7 && self.days()[index]
    }
}

/// One of the eight power on/off schedule slots (`0x1F`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerSlot {
    /// Slot index, `0..=7`.
    pub slot: u8,
    /// Whether this slot is armed.
    pub enabled: bool,
    /// `true` powers the device on, `false` powers it off.
    pub power_on: bool,
    /// Hour, `0..=23`.
    pub hour: u8,
    /// Minute, `0..=59`.
    pub minute: u8,
    /// Days this slot repeats on.
    pub days: WeekMask,
}

impl PowerSlot {
    /// Create a disabled slot.
    pub fn new(slot: u8) -> Self {
        PowerSlot {
            slot,
            enabled: false,
            power_on: true,
            hour: 0,
            minute: 0,
            days: WeekMask::NONE,
        }
    }

    /// Validate field ranges.
    ///
    /// # Errors
    /// Returns [`Error::OutOfRange`] for a bad slot, hour or minute.
    pub fn validate(&self) -> Result<()> {
        if self.slot > 7 {
            return Err(Error::out_of_range("slot", i64::from(self.slot), "0..=7"));
        }
        if self.hour > 23 {
            return Err(Error::out_of_range("hour", i64::from(self.hour), "0..=23"));
        }
        if self.minute > 59 {
            return Err(Error::out_of_range(
                "minute",
                i64::from(self.minute),
                "0..=59",
            ));
        }
        Ok(())
    }

    /// The `0x1F` write frame.
    ///
    /// # Errors
    /// Returns an error if validation fails.
    pub fn to_frame(&self) -> Result<Frame> {
        self.validate()?;
        Ok(Frame::command(
            Command::PowerSchedule,
            vec![
                0x01,
                self.slot,
                u8::from(self.enabled),
                u8::from(self.power_on),
                self.hour,
                self.minute,
                self.days.as_u8(),
                0x00,
                0x00,
                0x00,
            ],
        ))
    }

    /// The `0x1F` read frame.
    pub fn read_frame() -> Frame {
        Frame::command(Command::PowerSchedule, vec![0x00])
    }
}

/// An alarm (早安唤醒).
///
/// `AlarmTime` is **Unix epoch seconds** — unlike [`TimePlanItem`], which uses
/// seconds since midnight.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Alarm {
    /// Device-side alarm id.
    pub alarm_id: u32,
    /// Display name.
    pub name: String,
    /// Trigger time, **epoch seconds**.
    pub time: u64,
    /// Whether the alarm is armed.
    pub enabled: bool,
    /// Early-wake flag.
    pub early_flag: u8,
    /// Colour string, e.g. `"/38A"`.
    pub color: String,
    /// Server-side image file id.
    pub image_file_id: String,
    /// Five LCD image slots.
    pub lcd_image_array: [String; 5],
    /// Music info.
    pub music_info: String,
    /// Recorded voice file id.
    pub record_file_id: String,
    /// Seven repeat flags. Index 0 is Sunday.
    pub repeat: [u8; 7],
    /// FM frequency. `f64` for the same reason as [`crate::config::SysConf::latitude`].
    pub sound_fm: f64,
    /// System sound id.
    pub sound_system: u8,
    /// Sound type.
    pub sound_type: u8,
    /// Last update, epoch seconds.
    pub update_time: u64,
    /// Playback volume, `0..=100`.
    pub volume: u8,
}

impl Alarm {
    /// The `Alarm/Set` JSON body.
    ///
    /// The device treats this as a **full record**: toggling an alarm resends
    /// every field, so a partial body would clear the rest.
    ///
    /// # Errors
    /// Returns [`Error::OutOfRange`] when `volume` exceeds 100.
    pub fn to_json(&self) -> Result<serde_json::Value> {
        if self.volume > 100 {
            return Err(Error::out_of_range(
                "Volume",
                i64::from(self.volume),
                "0..=100",
            ));
        }
        Ok(serde_json::json!({
            "Command": "Alarm/Set",
            "AlarmId": self.alarm_id,
            "AlarmName": self.name,
            "AlarmTime": self.time,
            "Color": self.color,
            "EarlyFlag": self.early_flag,
            "EnableFlag": u8::from(self.enabled),
            "ImageFileId": self.image_file_id,
            "LcdImageArray": self.lcd_image_array,
            "MusicInfo": self.music_info,
            "RecordFileId": self.record_file_id,
            "RepeatArray": self.repeat,
            "SoundFm": self.sound_fm,
            "SoundSystem": self.sound_system,
            "SoundType": self.sound_type,
            "UpdateTime": self.update_time,
            "Volume": self.volume,
        }))
    }

    /// A silent copy, for tests and for arming without waking anyone.
    pub fn silenced(&self) -> Self {
        let mut copy = self.clone();
        copy.volume = 0;
        copy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_of_day_round_trips() {
        for (text, expected) in [
            ("00:00", 0),
            ("09:00", 32_400),
            ("09:30", 34_200),
            ("14:30", 52_200),
            ("16:30", 59_400),
            ("23:59", 86_340),
            ("23:59:59", 86_399),
        ] {
            assert_eq!(parse_time_of_day(text).unwrap(), expected, "{text}");
        }
        assert_eq!(format_time_of_day(32_400), "09:00:00");
    }

    #[test]
    fn rejects_bad_time_of_day() {
        assert!(parse_time_of_day("24:00").is_err());
        assert!(parse_time_of_day("09:60").is_err());
        assert!(parse_time_of_day("09").is_err());
        assert!(parse_time_of_day("09:00:00:00").is_err());
        assert!(parse_time_of_day("ab:cd").is_err());
    }

    #[test]
    fn plan_item_json_matches_captured_shape() {
        let item = TimePlanItem::clock(1084, 32_400, 34_200).with_cycle([1, 1, 1, 1, 1, 1, 1]);
        let json = item.to_json().unwrap();
        assert_eq!(json["Command"], "TimePlan/SendOneByOne");
        assert_eq!(json["PlanItemType"], 0);
        assert_eq!(json["PlanItemClockId"], 1084);
        assert_eq!(json["PlanItemStart"], 32_400);
        assert_eq!(json["PlanItemEnd"], 34_200);
        assert_eq!(json["PlanItemCycle"].as_array().unwrap().len(), 7);
        assert_eq!(json["PlanItemCycle"][0]["Week"], 1);
    }

    #[test]
    fn plan_item_rejects_epoch_seconds() {
        // The mistake that cost a debugging round: epoch seconds are far too large.
        let item = TimePlanItem::clock(1084, 1_796_970_113, 1_796_970_113 + 600);
        assert!(item.validate().is_err());
    }

    #[test]
    fn plan_item_rejects_inverted_window() {
        let item = TimePlanItem::clock(1084, 34_200, 32_400);
        assert!(item.validate().is_err());
    }

    #[test]
    fn picture_plan_item_requires_file_id() {
        let mut item = TimePlanItem::clock(0, 100, 200);
        item.item_type = PlanItemType::Picture;
        assert!(item.validate().is_err());
        item.file_id = "group1/M00/13/EC/x.jpg".into();
        assert!(item.validate().is_ok());
    }

    #[test]
    fn week_mask_matches_captured_monday_friday() {
        // Captured: Monday + Friday = 0x22.
        let mut days = [false; 7];
        days[1] = true; // Monday
        days[5] = true; // Friday
        let mask = WeekMask::from_days(days);
        assert_eq!(mask.as_u8(), 0x22);
        assert!(mask.is_set(1));
        assert!(mask.is_set(5));
        assert!(!mask.is_set(0));
        assert_eq!(mask.days(), days);
    }

    #[test]
    fn week_mask_sunday_is_bit_six() {
        let mut days = [false; 7];
        days[0] = true;
        assert_eq!(WeekMask::from_days(days).as_u8(), 0b0100_0000);
        days = [false; 7];
        days[6] = true;
        assert_eq!(WeekMask::from_days(days).as_u8(), 0b0000_0001);
    }

    #[test]
    fn power_slot_frames_match_capture() {
        // Every captured sample is spelled out explicitly, including the mode byte:
        // the plain enable/disable samples were captured with mode = 0 (power off),
        // and only the "开机" sample carries mode = 1.
        let off_slot = |slot: u8, enabled: bool| PowerSlot {
            slot,
            enabled,
            power_on: false,
            hour: 0,
            minute: 0,
            days: WeekMask::NONE,
        };

        // Captured: enable slot0 = 01000100000000000000.
        assert_eq!(
            off_slot(0, true).to_frame().unwrap().payload,
            hex("01000100000000000000")
        );
        // Captured: disable = 01000000000000000000.
        assert_eq!(
            off_slot(0, false).to_frame().unwrap().payload,
            hex("01000000000000000000")
        );
        // Captured: slot1 enable = 01010100000000000000.
        assert_eq!(
            off_slot(1, true).to_frame().unwrap().payload,
            hex("01010100000000000000")
        );
        // Captured: slot2 enable = 01020100000000000000.
        assert_eq!(
            off_slot(2, true).to_frame().unwrap().payload,
            hex("01020100000000000000")
        );

        // Captured: 开机 + Mon/Fri = 01000101000022000000.
        let mon_fri = PowerSlot {
            slot: 0,
            enabled: true,
            power_on: true,
            hour: 0,
            minute: 0,
            days: WeekMask::from_days([false, true, false, false, false, true, false]),
        };
        assert_eq!(
            mon_fri.to_frame().unwrap().payload,
            hex("01000101000022000000")
        );

        // Captured: hour 02 = 01000101020022000000.
        let hour2 = PowerSlot { hour: 2, ..mon_fri };
        assert_eq!(
            hour2.to_frame().unwrap().payload,
            hex("01000101020022000000")
        );
    }

    #[test]
    fn power_slot_read_frame_asks_for_every_slot() {
        assert_eq!(PowerSlot::read_frame().payload, vec![0x00]);
    }

    #[test]
    fn power_slot_rejects_out_of_range() {
        let base = PowerSlot::new(0);
        assert!(PowerSlot { slot: 8, ..base }.to_frame().is_err());
        assert!(PowerSlot { hour: 24, ..base }.to_frame().is_err());
        assert!(PowerSlot { minute: 60, ..base }.to_frame().is_err());
    }

    #[test]
    fn alarm_json_matches_captured_fields() {
        let alarm = Alarm {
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
            repeat: [0; 7],
            sound_fm: 87.5,
            sound_system: 8,
            sound_type: 0,
            update_time: 1_709_714_106,
            volume: 50,
        };
        let json = alarm.to_json().unwrap();
        assert_eq!(json["Command"], "Alarm/Set");
        assert_eq!(json["AlarmTime"], 1_797_033_600u64, "epoch seconds");
        assert_eq!(json["EnableFlag"], 1);
        assert_eq!(json["Volume"], 50);
        assert_eq!(json["LcdImageArray"].as_array().unwrap().len(), 5);
        assert_eq!(json["RepeatArray"].as_array().unwrap().len(), 7);
    }

    #[test]
    fn alarm_toggle_resends_full_record() {
        let mut alarm = Alarm {
            alarm_id: 1,
            name: "a".into(),
            time: 1_000,
            enabled: true,
            early_flag: 0,
            color: String::new(),
            image_file_id: "keep-me".into(),
            lcd_image_array: Default::default(),
            music_info: String::new(),
            record_file_id: String::new(),
            repeat: [0; 7],
            sound_fm: 0.0,
            sound_system: 0,
            sound_type: 0,
            update_time: 0,
            volume: 10,
        };
        let on = alarm.to_json().unwrap();
        alarm.enabled = false;
        let off = alarm.to_json().unwrap();
        assert_eq!(on["EnableFlag"], 1);
        assert_eq!(off["EnableFlag"], 0);
        assert_eq!(off["ImageFileId"], "keep-me", "other fields must survive");
    }

    #[test]
    fn alarm_rejects_loud_volume_and_can_be_silenced() {
        let alarm = Alarm {
            alarm_id: 1,
            name: String::new(),
            time: 0,
            enabled: false,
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
            volume: 101,
        };
        assert!(alarm.to_json().is_err());
        assert_eq!(alarm.silenced().volume, 0);
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }
}

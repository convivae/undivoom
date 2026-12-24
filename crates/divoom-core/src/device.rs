//! Device state: volume, screen, clock faces, time sync and weather.

use crate::command::{Command, Ext, ScreenState};
use crate::error::{Error, Result};
use crate::frame::Frame;

/// Volume levels the firmware quantises to.
///
/// Sending 15, 50 or 100 all read back as 15 — only `0` is silent.
pub const MAX_VOLUME_LEVEL: u8 = 15;

/// Read the volume (`0x09`).
pub fn read_volume_frame() -> Frame {
    Frame::command(Command::GetVolume, Vec::new())
}

/// Set the volume (`0x08`).
///
/// # Errors
/// Returns [`Error::OutOfRange`] above 100, the largest value the App sends.
pub fn set_volume_frame(level: u8) -> Result<Frame> {
    if level > 100 {
        return Err(Error::out_of_range("volume", i64::from(level), "0..=100"));
    }
    Ok(Frame::command(Command::SetVolume, vec![level]))
}

/// Mute the speaker.
///
/// The device has its own speaker, so muting the phone does nothing. Only level
/// `0` is silent, and the result must be confirmed with [`read_volume_frame`].
pub fn mute_frame() -> Frame {
    Frame::command(Command::SetVolume, vec![0x00])
}

/// Whether an `0x09` reply reports silence.
pub fn reply_is_silent(data: &[u8]) -> bool {
    data.first() == Some(&0x00)
}

/// Decode an `0x09` reply into a volume level.
pub fn parse_volume(data: &[u8]) -> Result<u8> {
    data.first().copied().ok_or(Error::ShortPayload {
        expected: 1,
        actual: 0,
    })
}

/// Read the current panel brightness (`0x31`).
///
/// Verified on hardware: MiniToo replies `04 31 55 <brightness:u8>`.
pub fn read_brightness_frame() -> Frame {
    Frame::command(Command::GetBrightness, Vec::new())
}

/// Decode a `0x31` reply into a brightness percentage (`0..=100`).
pub fn parse_brightness(data: &[u8]) -> Result<u8> {
    data.first().copied().ok_or(Error::ShortPayload {
        expected: 1,
        actual: 0,
    })
}

/// Build `Channel/SetBrightness` JSON (`0..=100`).
///
/// # Errors
/// Returns [`Error::OutOfRange`] when `brightness > 100`.
pub fn set_brightness_json(brightness: u8) -> Result<serde_json::Value> {
    if brightness > 100 {
        return Err(Error::out_of_range(
            "brightness",
            i64::from(brightness),
            "0..=100",
        ));
    }
    Ok(serde_json::json!({
        "Command": "Channel/SetBrightness",
        "Brightness": brightness,
    }))
}

/// Control the screen (`BD 2F`).
pub fn screen_frame(state: ScreenState) -> Frame {
    Frame::command(Command::Ext, vec![Ext::ScreenCtrl.as_u8(), state.as_u8()])
}

/// Read the clock id the device currently shows (`BD 2A`).
pub fn read_clock_id_frame() -> Frame {
    Frame::command(Command::Ext, vec![Ext::GetClockId.as_u8()])
}

/// Parse a `BD 2A` reply into the current clock id.
pub fn parse_clock_id(data: &[u8]) -> Result<u32> {
    if data.len() < 5 || data[0] != Ext::GetClockId.as_u8() {
        return Err(Error::ShortPayload {
            expected: 5,
            actual: data.len(),
        });
    }
    Ok(u32::from_le_bytes([data[1], data[2], data[3], data[4]]))
}

/// Parse a `BD 30` device file request into the requested server file id.
///
/// `data` is the ACK data after `04 BD 55`, beginning with sub-command `0x30`:
/// `30 idLength:u8 fileId[idLength]`.
///
/// # Errors
/// Returns [`Error::Malformed`] for the wrong sub-command or a truncated id.
pub fn parse_zstd_file_request(data: &[u8]) -> Result<&[u8]> {
    if data.first() != Some(&Ext::GetZstdDecodeFileInfo.as_u8()) {
        return Err(Error::Malformed("not a BD 30 file request"));
    }
    let len = *data.get(1).ok_or(Error::ShortPayload {
        expected: 2,
        actual: data.len(),
    })? as usize;
    let id = data.get(2..2 + len).ok_or(Error::ShortPayload {
        expected: 2 + len,
        actual: data.len(),
    })?;
    Ok(id)
}

/// Clock ids captured from a working device.
///
/// The device will not honour [`select_clock_json`] unless it has been told about
/// these ids first — see [`register_clock_list_json`].
///
/// Recaptured from the App on 2026-12-15 after it created a custom-animation
/// item: the answer to `Channel/DeviceGetMyClock` was
/// `[984,1084,1081,1085,1086,1082,992,862,866,900,995,1018,872,996,993]`.
/// `984` only works once the device has been told about it, so leaving it out of
/// this list makes every custom-animation switch fail silently.
pub const KNOWN_CLOCK_IDS: [u32; 15] = [
    984, 1084, 1081, 1085, 1086, 1082, 992, 862, 866, 900, 995, 1018, 872, 996, 993,
];

/// The flip clock the user normally keeps on the device.
pub const DEFAULT_CLOCK_ID: u32 = 996;

/// Stop any active file transfer (`0x9F`).
///
/// Required before a clock switch when the device is stuck in a slideshow: on its
/// own `Channel/SetClockSelectId` has no effect.
pub fn hot_pause_frame() -> Frame {
    Frame::command(Command::HotPause, Vec::new())
}

/// Ask the device to sync its info (`BD 2B 00`).
///
/// The device answers by pushing JSON requests — notably
/// `Channel/DeviceGetMyClock`, which must be answered with
/// [`register_clock_list_json`] before any clock can be selected.
pub fn device_info_frame() -> Frame {
    Frame::command(Command::Ext, vec![Ext::GetDeviceInfo.as_u8(), 0x00])
}

/// Switch the panel to the sound-reactive "mixer" display (`0x6A`).
///
/// Measured on hardware: `on = true` replaced the clock face with the mixer
/// screen, `on = false` brought the clock back without any other command. The
/// device does **not** acknowledge this frame, and the App sends nothing else
/// when the mixer page opens — `Mixer/Start`/`Mixer/Set` appear in the
/// decompiled sources but are never used by the MiniToo.
///
/// Because there is no ack, a caller can only confirm the effect by looking at
/// the panel. Treat this as "sent", never "visible".
pub fn mixer_frame(on: bool) -> Frame {
    Frame::command(Command::Mixer, vec![0x00, 0x00, u8::from(on)])
}

/// Enter or leave the game list (`0xA0`).
///
/// `[01,01]` when the App opens the game list, `[00,00]` when it closes. Unlike
/// [`mixer_frame`] the device answers with an empty acknowledgement, so "acked"
/// is verifiable; whether a game list is actually on screen is not.
pub fn game_list_frame(enter: bool) -> Frame {
    let flag = u8::from(enter);
    Frame::command(Command::GameList, vec![flag, flag])
}

/// Answer the device's `Channel/DeviceGetMyClock` request.
pub fn register_clock_list_json(clock_ids: &[u32]) -> serde_json::Value {
    serde_json::json!({
        "Command": "Channel/DeviceGetMyClock",
        "ClockList": clock_ids,
    })
}

/// Switch to a clock face.
pub fn select_clock_json(clock_id: u32) -> serde_json::Value {
    serde_json::json!({
        "Command": "Channel/SetClockSelectId",
        "ClockId": clock_id,
    })
}

/// Custom-animation slot geometry: **64x64**, not the 160x128 panel.
///
/// Captured file from the App: `25 04 0224 04 04 00000294` — 4 frames, 548 ms,
/// `rowCnt=4`, `colCnt=4`; decompressing gives 49,152 bytes = 4 x 64 x 64 x 3.
pub const CUSTOM_ANIMATION_PANEL: (u32, u32) = (64, 64);

/// Clock id of custom animation slot 1 (captured from the App).
pub const CUSTOM_ANIMATION_SLOT_1: u32 = 984;

/// Build `Channel/SetCustom`, which makes the device ask for a file via `BD 30`.
///
/// Only the fields the device needs are set: it echoes `FileId` back in the
/// `BD 30` request, so the id does not have to exist on Divoom's servers when
/// the caller intends to supply its own bytes.
#[must_use]
pub fn set_custom_json(
    clock_id: u32,
    custom_id: u32,
    file_id: &str,
    page: u32,
) -> serde_json::Value {
    serde_json::json!({
        "Command": "Channel/SetCustom",
        "ClockId": clock_id,
        "CustomId": custom_id,
        "CustomPageIndex": page,
        "FileId": file_id,
        "AuthorId": 0,
        "GalleryId": 0,
        "Language": "zh-hans",
        "LcdIndependence": 0,
        "LcdIndex": 0,
        "PageIndex": 0,
        "ParentClockId": 0,
        "ParentItemId": "",
    })
}

/// Stable `CustomId` for content the client supplies itself.
///
/// Verified on hardware: the device does **not** validate `CustomId` against
/// Divoom's servers, so a fabricated value creates a working gallery page. Using
/// a hash of the file id keeps repeated writes on one page instead of appending a
/// new artwork every time.
#[must_use]
pub fn local_custom_id(file_id: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in file_id.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    // Keep the top bit clear so the value stays a small positive integer in JSON.
    (hash & 0x7fff_ffff).max(1)
}

/// Tells the device how long each artwork of a custom-animation clock stays on screen.
///
/// Saving artworks alone leaves the face showing its placeholder graphic: the device
/// needs this command before it starts cycling the uploaded content. The App sends it
/// (and a clock switch) whenever the gallery time is set. Measured sample:
/// `Channel/SetCustomGalleryTime` with `SingleGalleryTime: 5`.
pub fn set_custom_gallery_time_json(
    clock_id: u32,
    custom_id: u32,
    single_gallery_time: u32,
    gallery_show_time_flag: u32,
) -> serde_json::Value {
    serde_json::json!({
        "Command": "Channel/SetCustomGalleryTime",
        "ClockId": clock_id,
        "CustomId": custom_id,
        "SingleGalleryTime": single_gallery_time,
        "GalleryShowTimeFlag": gallery_show_time_flag,
        "SoundOnOff": 0,
        "Language": "zh-hans",
        "LcdIndependence": 0,
        "LcdIndex": 0,
        "PageIndex": 0,
        "ParentClockId": 0,
        "ParentItemId": "",
    })
}

/// The steps that return a device to a clock face.
///
/// The minimal recovery is `0x9F` then a clock switch, but the switch only works
/// once the device has been told about the clock list — so a full recovery also
/// sends `BD 2B 00` and answers the resulting request.
///
/// Returned in order; a caller sends each frame and waits for the device to settle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryStep {
    /// Stop an active file transfer.
    HotPause,
    /// Ask the device to sync, which makes it request the clock list.
    DeviceInfo,
    /// Answer the clock-list request.
    RegisterClockList(Vec<u32>),
    /// Switch to a clock face.
    SelectClock(u32),
}

/// Build a recovery sequence.
///
/// `from_slideshow` controls whether `0x9F` is needed: it is required to leave a
/// slideshow, but for a plain gallery or no-signal state the clock switch alone
/// is enough.
pub fn recovery_plan(clock_id: u32, from_slideshow: bool, clock_ids: &[u32]) -> Vec<RecoveryStep> {
    let mut steps = Vec::new();
    if from_slideshow {
        steps.push(RecoveryStep::HotPause);
    }
    steps.push(RecoveryStep::DeviceInfo);
    steps.push(RecoveryStep::RegisterClockList(clock_ids.to_vec()));
    steps.push(RecoveryStep::SelectClock(clock_id));
    steps
}

/// Build the frame for a [`RecoveryStep`], if it is a binary one.
///
/// Returns `None` for JSON steps, which the caller should send as JSON.
pub fn recovery_frame(step: &RecoveryStep) -> Option<Frame> {
    match step {
        RecoveryStep::HotPause => Some(hot_pause_frame()),
        RecoveryStep::DeviceInfo => Some(device_info_frame()),
        RecoveryStep::RegisterClockList(_) | RecoveryStep::SelectClock(_) => None,
    }
}

/// Build the JSON for a [`RecoveryStep`], if it is a JSON one.
pub fn recovery_json(step: &RecoveryStep) -> Option<serde_json::Value> {
    match step {
        RecoveryStep::RegisterClockList(ids) => Some(register_clock_list_json(ids)),
        RecoveryStep::SelectClock(id) => Some(select_clock_json(*id)),
        _ => None,
    }
}

/// Wall-clock time to push with `0x18`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WallClock {
    /// Full year, e.g. 2026.
    pub year: u16,
    /// Month, `1..=12`.
    pub month: u8,
    /// Day of month, `1..=31`.
    pub day: u8,
    /// Hour, `0..=23`.
    pub hour: u8,
    /// Minute, `0..=59`.
    pub minute: u8,
    /// Second, `0..=59`.
    pub second: u8,
    /// Day of week, `0` = Sunday through `6` = Saturday.
    pub weekday: u8,
}

impl WallClock {
    /// Build the `0x18` payload.
    ///
    /// Note the year is split little-endian across two bytes: `year % 100` then
    /// `year / 100`.
    ///
    /// # Errors
    /// Returns [`Error::OutOfRange`] for any field outside its range.
    pub fn to_frame(&self) -> Result<Frame> {
        let checks = [
            ("month", i64::from(self.month), 1, 12),
            ("day", i64::from(self.day), 1, 31),
            ("hour", i64::from(self.hour), 0, 23),
            ("minute", i64::from(self.minute), 0, 59),
            ("second", i64::from(self.second), 0, 59),
            ("weekday", i64::from(self.weekday), 0, 6),
        ];
        for (name, value, min, max) in checks {
            if value < min || value > max {
                return Err(Error::out_of_range(name, value, "in range"));
            }
        }
        Ok(Frame::command(
            Command::SetSystemTime,
            vec![
                (self.year % 100) as u8,
                (self.year / 100) as u8,
                self.month,
                self.day,
                self.hour,
                self.minute,
                self.second,
                self.weekday,
            ],
        ))
    }
}

/// One weather sample: a value and an icon code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeatherSample {
    /// Temperature step or value, as the device expects it.
    pub value: u8,
    /// Weather icon code.
    pub icon: u8,
}

/// A weather push (`0x5D`).
///
/// Layout from `CmdManager.N2`: a timestamp, a sample count, then two bytes per
/// sample, followed by three zero bytes of padding.
///
/// The padding is an artefact of the App allocating `num.length + 10` bytes and
/// only filling `7 + num.length`; it is not data and must still be sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Weather {
    /// Year, e.g. 2026.
    pub year: u16,
    /// Month, `1..=12`.
    pub month: u8,
    /// Day, `1..=31`.
    pub day: u8,
    /// Hour, `0..=23`.
    pub hour: u8,
    /// Minute, `0..=59`.
    pub minute: u8,
    /// The samples.
    pub samples: Vec<WeatherSample>,
}

impl Weather {
    /// Build the `0x5D` payload.
    ///
    /// # Errors
    /// Returns [`Error::OutOfRange`] for more than 255 samples or an invalid date.
    pub fn to_frame(&self) -> Result<Frame> {
        if self.samples.len() > 255 {
            return Err(Error::out_of_range(
                "sample count",
                self.samples.len() as i64,
                "0..=255",
            ));
        }
        if !(1..=12).contains(&self.month) {
            return Err(Error::out_of_range(
                "month",
                i64::from(self.month),
                "1..=12",
            ));
        }
        if !(1..=31).contains(&self.day) {
            return Err(Error::out_of_range("day", i64::from(self.day), "1..=31"));
        }
        let mut payload = Vec::with_capacity(self.samples.len() * 2 + 10);
        payload.extend_from_slice(&self.year.to_le_bytes());
        payload.push(self.month);
        payload.push(self.day);
        payload.push(self.hour);
        payload.push(self.minute);
        payload.push(self.samples.len() as u8);
        for sample in &self.samples {
            payload.push(sample.value);
            payload.push(sample.icon);
        }
        payload.extend_from_slice(&[0x00, 0x00, 0x00]); // App-side padding
        Ok(Frame::command(Command::Weather, payload))
    }

    /// Parse a captured `0x5D` payload.
    ///
    /// # Errors
    /// Returns [`Error::ShortPayload`] when the payload is truncated.
    pub fn from_payload(payload: &[u8]) -> Result<Self> {
        if payload.len() < 7 {
            return Err(Error::ShortPayload {
                expected: 7,
                actual: payload.len(),
            });
        }
        let count = usize::from(payload[6]);
        let needed = 7 + count * 2;
        if payload.len() < needed {
            return Err(Error::ShortPayload {
                expected: needed,
                actual: payload.len(),
            });
        }
        let samples = (0..count)
            .map(|i| WeatherSample {
                value: payload[7 + i * 2],
                icon: payload[8 + i * 2],
            })
            .collect();
        Ok(Weather {
            year: u16::from_le_bytes([payload[0], payload[1]]),
            month: payload[2],
            day: payload[3],
            hour: payload[4],
            minute: payload[5],
            samples,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_animation_geometry_matches_captured_file() {
        // Captured file header from the App: 25 04 0224 04 04 00000294.
        // 4 frames at 548 ms, rowCnt/colCnt 4 -> 64x64; decompressed size 49152.
        assert_eq!(CUSTOM_ANIMATION_PANEL, (64, 64));
        let (width, height) = CUSTOM_ANIMATION_PANEL;
        assert_eq!(width * height * 3 * 4, 49_152);
        let panel = crate::panel::Panel::new(width, height).unwrap();
        assert_eq!((panel.row_cnt(), panel.col_cnt()), (4, 4));
        assert_eq!(CUSTOM_ANIMATION_SLOT_1, 984);
    }

    #[test]
    fn set_custom_json_carries_the_fields_the_device_echoes() {
        let json = set_custom_json(CUSTOM_ANIMATION_SLOT_1, 1, "local-id", 0);
        assert_eq!(json["Command"], "Channel/SetCustom");
        assert_eq!(json["ClockId"], 984u32);
        assert_eq!(json["FileId"], "local-id");
        assert_eq!(json["CustomPageIndex"], 0);
    }

    #[test]
    fn local_custom_id_is_stable_and_nonzero() {
        assert_eq!(local_custom_id("minitoo-local-animation"), 1_730_041_401);
        assert_ne!(local_custom_id("a"), local_custom_id("b"));
        assert_ne!(local_custom_id(""), 0);
    }

    #[test]
    fn set_custom_gallery_time_json_matches_the_capture() {
        let json = set_custom_gallery_time_json(CUSTOM_ANIMATION_SLOT_1, 0, 5, 0);
        assert_eq!(json["Command"], "Channel/SetCustomGalleryTime");
        assert_eq!(json["ClockId"], 984u32);
        assert_eq!(json["SingleGalleryTime"], 5u32);
        assert_eq!(json["GalleryShowTimeFlag"], 0u32);
        assert_eq!(json["CustomId"], 0u32);
    }

    #[test]
    fn zstd_file_request_parses_bd30() {
        // Captured: BD 55 30 33 <51-char file id>.
        let mut data = vec![0x30, 0x03];
        data.extend_from_slice(b"abc");
        assert_eq!(parse_zstd_file_request(&data).unwrap(), b"abc");
        assert!(parse_zstd_file_request(&[0x30, 0x05, b'a']).is_err());
        assert!(parse_zstd_file_request(&[0x29, 0x00]).is_err());
    }

    #[test]
    fn mixer_frame_matches_capture() {
        // Captured by HCI when the App opened 炫音工厂 at 18:26:50, and again at
        // 18:33:50: `6a 00 00 01`. The exit frame `6a 00 00 00` followed 14 s
        // later. Both were confirmed visually on the panel.
        assert_eq!(mixer_frame(true).encode(), hex("0106006a000001710002"));
        assert_eq!(mixer_frame(false).encode(), hex("0106006a000000700002"));
        assert_eq!(mixer_frame(true).cmd, Command::Mixer.as_u8());
    }

    #[test]
    fn game_list_frame_matches_capture() {
        // Captured by HCI when the App opened 趣味游戏 at 18:06:19 and closed it
        // 4 s later; reproduced at 18:07, 18:12. Acks carry an empty payload.
        assert_eq!(game_list_frame(true).encode(), hex("010500a00101a70002"));
        assert_eq!(game_list_frame(false).encode(), hex("010500a00000a50002"));
    }

    #[test]
    fn volume_frames_match_capture() {
        assert_eq!(read_volume_frame().payload, Vec::<u8>::new());
        assert_eq!(set_volume_frame(0).unwrap().payload, vec![0x00]);
        assert_eq!(set_volume_frame(100).unwrap().payload, vec![100]);
        assert_eq!(mute_frame().payload, vec![0x00]);
        assert!(set_volume_frame(101).is_err());
    }

    #[test]
    fn silence_detection_matches_capture() {
        // Captured: `data=00` after mute, `data=0f` after setting 100.
        assert!(reply_is_silent(&[0x00]));
        assert!(!reply_is_silent(&[0x0f]));
        assert!(!reply_is_silent(&[]));
        assert_eq!(parse_volume(&[0x0f]).unwrap(), 15);
        assert!(parse_volume(&[]).is_err());
    }

    #[test]
    fn screen_frames_match_capture() {
        // Captured: query = BD 2f 02, reply data = 2f 01 (screen on).
        assert_eq!(screen_frame(ScreenState::Query).payload, vec![0x2F, 0x02]);
        assert_eq!(screen_frame(ScreenState::On).payload, vec![0x2F, 0x01]);
        assert_eq!(screen_frame(ScreenState::Off).payload, vec![0x2F, 0x00]);
    }

    #[test]
    fn clock_id_parsing() {
        // BD 2A reply: 2a then u32LE.
        assert_eq!(
            parse_clock_id(&[0x2A, 0xE4, 0x03, 0x00, 0x00]).unwrap(),
            996
        );
        assert!(parse_clock_id(&[0x2A, 0x00]).is_err());
        assert!(
            parse_clock_id(&[0x2B, 0, 0, 0, 0]).is_err(),
            "wrong sub-command"
        );
    }

    #[test]
    fn recovery_plan_for_slideshow_includes_hot_pause() {
        let plan = recovery_plan(DEFAULT_CLOCK_ID, true, &KNOWN_CLOCK_IDS);
        assert_eq!(plan[0], RecoveryStep::HotPause);
        assert_eq!(plan.len(), 4);
        assert_eq!(plan[3], RecoveryStep::SelectClock(DEFAULT_CLOCK_ID));
    }

    #[test]
    fn recovery_plan_for_gallery_skips_hot_pause() {
        let plan = recovery_plan(DEFAULT_CLOCK_ID, false, &KNOWN_CLOCK_IDS);
        assert!(!plan.contains(&RecoveryStep::HotPause));
        assert_eq!(plan.len(), 3);
    }

    #[test]
    fn recovery_steps_map_to_the_right_wire_form() {
        let plan = recovery_plan(996, true, &KNOWN_CLOCK_IDS);
        assert_eq!(
            recovery_frame(&plan[0]).unwrap().cmd,
            Command::HotPause.as_u8()
        );
        assert_eq!(recovery_frame(&plan[1]).unwrap().cmd, Command::Ext.as_u8());
        assert!(recovery_frame(&plan[2]).is_none(), "clock list is JSON");
        assert_eq!(
            recovery_json(&plan[2]).unwrap()["ClockList"]
                .as_array()
                .unwrap()
                .len(),
            KNOWN_CLOCK_IDS.len()
        );
        assert_eq!(recovery_json(&plan[3]).unwrap()["ClockId"], 996);
    }

    #[test]
    fn clock_list_registration_uses_captured_ids() {
        let json = register_clock_list_json(&KNOWN_CLOCK_IDS);
        assert_eq!(json["Command"], "Channel/DeviceGetMyClock");
        let ids = json["ClockList"].as_array().unwrap();
        // 984 goes first: the device only honours a custom-animation switch once
        // the slot id is part of this list.
        assert_eq!(ids[0], 984);
        assert_eq!(ids[14], 993);
    }

    #[test]
    fn time_sync_splits_the_year() {
        let clock = WallClock {
            year: 2026,
            month: 12,
            day: 11,
            hour: 14,
            minute: 0,
            second: 0,
            weekday: 5, // Friday
        };
        let frame = clock.to_frame().unwrap();
        assert_eq!(frame.cmd, Command::SetSystemTime.as_u8());
        assert_eq!(frame.payload, vec![26, 20, 12, 11, 14, 0, 0, 5]);
    }

    #[test]
    fn time_sync_rejects_out_of_range() {
        let base = WallClock {
            year: 2026,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
            weekday: 0,
        };
        assert!(WallClock { month: 13, ..base }.to_frame().is_err());
        assert!(WallClock { day: 0, ..base }.to_frame().is_err());
        assert!(WallClock { hour: 24, ..base }.to_frame().is_err());
        assert!(WallClock { weekday: 7, ..base }.to_frame().is_err());
    }

    #[test]
    fn weather_matches_captured_payload() {
        // Captured from the App's connection: 2026-12-11 14:00, 40 samples, 90 bytes.
        let captured = hex(
            "ea070c0b0e002809040a0d0a0d0a0d090d0a0d0a040c040d040c0f0c0f0c0f0c0f0d0f0d\
             060e060d060d0f0c0f0b0f0a0f0a0d0a060a040a04090f090d080d080d080d08040906080607\
             0f060f070f070f070f07040706000000",
        );
        assert_eq!(captured.len(), 90);
        let weather = Weather::from_payload(&captured).unwrap();
        assert_eq!(weather.year, 2026);
        assert_eq!(weather.month, 12);
        assert_eq!(weather.day, 11);
        assert_eq!(weather.hour, 14);
        assert_eq!(weather.minute, 0);
        assert_eq!(weather.samples.len(), 40);
        assert_eq!(weather.samples[0], WeatherSample { value: 9, icon: 4 });

        // Re-encoding must reproduce the capture byte for byte.
        assert_eq!(weather.to_frame().unwrap().payload, captured);
    }

    #[test]
    fn weather_payload_is_seven_plus_samples_plus_three() {
        let weather = Weather {
            year: 2026,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            samples: vec![WeatherSample { value: 1, icon: 2 }; 3],
        };
        // 7 header + 3*2 samples + 3 padding
        assert_eq!(weather.to_frame().unwrap().payload.len(), 16);
    }

    fn hex(s: &str) -> Vec<u8> {
        let cleaned: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        (0..cleaned.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&cleaned[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn brightness_frames_and_json_match_capture() {
        // Captured on MiniToo: 0x31 -> ack 04 31 55 23 (35%).
        let frame = read_brightness_frame();
        assert_eq!(frame.cmd, Command::GetBrightness.as_u8());
        assert!(frame.payload.is_empty());
        assert_eq!(parse_brightness(&[0x23]).unwrap(), 35);
        assert!(parse_brightness(&[]).is_err());

        // Captured minimal JSON: {"Command":"Channel/SetBrightness","Brightness":15}
        let json = set_brightness_json(15).unwrap();
        assert_eq!(json["Command"], "Channel/SetBrightness");
        assert_eq!(json["Brightness"], 15);
        assert!(set_brightness_json(101).is_err());
    }

    #[test]
    fn weather_rejects_bad_input() {
        let weather = Weather {
            year: 2026,
            month: 13,
            day: 1,
            hour: 0,
            minute: 0,
            samples: vec![],
        };
        assert!(weather.to_frame().is_err());
        assert!(Weather::from_payload(&[0, 0]).is_err());
        // Declares 2 samples but supplies none.
        assert!(Weather::from_payload(&[0, 0, 1, 1, 0, 0, 2]).is_err());
    }
}

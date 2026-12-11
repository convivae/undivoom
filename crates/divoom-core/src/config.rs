//! System configuration (`Sys/SetConf`).
//!
//! # `Sys/SetConf` is a full replace
//!
//! The device does **not** merge. Whatever you send becomes the entire
//! configuration; any field you omit is reset to its zero value. A partial write
//! silently wipes settings the user cared about.
//!
//! The safe flow, implemented by [`SysConf::patch`]:
//!
//! 1. read the current config (from the device or a cached copy),
//! 2. change only the fields you mean to change,
//! 3. send every field back,
//! 4. read back and diff.
//!
//! [`SysConf::to_json`] always emits all fields, so it cannot produce a partial
//! body by accident.

use crate::error::Result;
use serde::{Deserialize, Serialize};

/// Number of `LcdImageArray` slots the device reports.
pub const LCD_IMAGE_SLOTS: usize = 5;

/// The complete `Sys/SetConf` payload (33 fields).
///
/// Field names and types come from a captured 722-byte payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct SysConf {
    /// Minutes/seconds of inactivity before the panel locks. Captured as 600.
    pub lock_screen_time: u32,
    /// 24-hour clock display. `1` = 24h, `0` = 12h.
    pub time24_flag: u8,
    /// UI language. `1` = Simplified Chinese.
    pub language: u8,
    /// Temperature unit. `0` = Celsius, `1` = Fahrenheit.
    pub temperature_mode: u8,
    /// Date format selector.
    pub date_format: u8,
    /// Whether the device reconnects to Bluetooth automatically.
    pub bluetooth_auto_connect: u8,
    /// Automatic power-off delay. `0` = never.
    pub auto_power_off: u32,
    /// Notification sound selector.
    pub notification_sound: u8,
    /// Whether volume is restored on power-on.
    pub on_off_volume: u8,
    /// Screen protection / border mode.
    pub screen_protection: u8,
    /// Sound effect mode.
    pub sound_effect_mode: u8,
    /// Whether the 16x32 grid overlay shows.
    pub show_grid1632: u8,
    /// Startup image file id.
    pub startup_file_id: String,
    /// Five LCD image slots.
    pub lcd_image_array: [String; LCD_IMAGE_SLOTS],
    /// Time zone mode.
    pub time_zone_mode: u8,
    /// IANA time zone name, e.g. `Asia/Shanghai`.
    pub time_zone_name: String,
    /// POSIX time zone value, e.g. `CST-8`.
    pub time_zone_value: String,
    /// Whether the device installs updates automatically.
    pub device_auto_update: u8,
    /// Whether the microphone is disabled.
    pub disable_mic: u8,
    /// Colour temperature.
    pub color_temp: u8,
    /// Shake-to-switch angle. Unsupported on MiniToo.
    pub gyrate_angle: u8,
    /// Auto projection / highlight.
    pub high_light: u8,
    /// Latitude for weather.
    ///
    /// `f64`, not `f32`: JSON numbers are doubles, and widening an `f32` to
    /// `f64` turns `31.16` into `31.15999984741211` on the wire. The differential
    /// test against the Python harness caught exactly that.
    pub latitude: f64,
    /// Longitude for weather. See [`SysConf::latitude`] for why this is `f64`.
    pub longitude: f64,
    /// Weather location mode.
    pub location_mode: u8,
    /// Weather location city id.
    pub location_city_id: u32,
    /// Weather location city name.
    pub location_city_name: String,
    /// Whether the image is mirrored. Unsupported on MiniToo.
    pub mirror_flag: u8,
    /// Wind setting.
    pub wind: u8,
    /// Red white-balance gain.
    pub white_balance_r: u8,
    /// Green white-balance gain.
    pub white_balance_g: u8,
    /// Blue white-balance gain.
    pub white_balance_b: u8,
}

impl Default for SysConf {
    /// The configuration captured from a working device, safe to send whole.
    fn default() -> Self {
        SysConf {
            lock_screen_time: 600,
            time24_flag: 1,
            language: 1,
            temperature_mode: 0,
            date_format: 0,
            bluetooth_auto_connect: 1,
            auto_power_off: 0,
            notification_sound: 0,
            on_off_volume: 1,
            screen_protection: 0,
            sound_effect_mode: 1,
            show_grid1632: 1,
            startup_file_id: String::new(),
            lcd_image_array: Default::default(),
            time_zone_mode: 0,
            time_zone_name: "Asia/Shanghai".into(),
            time_zone_value: "CST-8".into(),
            device_auto_update: 1,
            disable_mic: 0,
            color_temp: 0,
            gyrate_angle: 0,
            high_light: 0,
            latitude: 31.16,
            longitude: 121.45,
            location_mode: 0,
            location_city_id: 0,
            location_city_name: String::new(),
            mirror_flag: 0,
            wind: 0,
            white_balance_r: 100,
            white_balance_g: 100,
            white_balance_b: 100,
        }
    }
}

impl SysConf {
    /// Apply `changes` to a copy of this configuration.
    ///
    /// Because `Sys/SetConf` replaces everything, this is the intended way to
    /// change one field: clone the known-good config, mutate it, send all of it.
    ///
    /// # Examples
    /// ```
    /// use divoom_core::config::SysConf;
    /// let conf = SysConf::default().patch(|c| c.time24_flag = 0);
    /// assert_eq!(conf.time24_flag, 0);
    /// assert_eq!(conf.language, 1, "untouched fields survive");
    /// ```
    pub fn patch(&self, changes: impl FnOnce(&mut SysConf)) -> SysConf {
        let mut copy = self.clone();
        changes(&mut copy);
        copy
    }

    /// The full `Sys/SetConf` JSON body.
    ///
    /// Every field is emitted, so the device cannot interpret this as a partial
    /// update.
    ///
    /// # Errors
    /// Returns [`crate::Error::Json`] if serialisation fails.
    pub fn to_json(&self) -> Result<serde_json::Value> {
        let mut value = serde_json::to_value(self)?;
        if let Some(object) = value.as_object_mut() {
            object.insert("Command".into(), "Sys/SetConf".into());
        }
        Ok(value)
    }

    /// Parse a `Sys/SetConf` body captured from the device or the App.
    ///
    /// # Errors
    /// Returns [`crate::Error::Json`] when the payload does not match the schema.
    pub fn from_json(value: &serde_json::Value) -> Result<Self> {
        Ok(serde_json::from_value(value.clone())?)
    }

    /// Field names that differ between `self` and `other`, in a stable order.
    ///
    /// Used after a write to confirm only the intended fields changed.
    pub fn diff(&self, other: &SysConf) -> Vec<&'static str> {
        let mut changed = Vec::new();
        macro_rules! cmp {
            ($field:ident, $label:literal) => {
                if self.$field != other.$field {
                    changed.push($label);
                }
            };
        }
        cmp!(lock_screen_time, "LockScreenTime");
        cmp!(time24_flag, "Time24Flag");
        cmp!(language, "Language");
        cmp!(temperature_mode, "TemperatureMode");
        cmp!(date_format, "DateFormat");
        cmp!(bluetooth_auto_connect, "BluetoothAutoConnect");
        cmp!(auto_power_off, "AutoPowerOff");
        cmp!(notification_sound, "NotificationSound");
        cmp!(on_off_volume, "OnOffVolume");
        cmp!(screen_protection, "ScreenProtection");
        cmp!(sound_effect_mode, "SoundEffectMode");
        cmp!(show_grid1632, "ShowGrid1632");
        cmp!(startup_file_id, "StartupFileId");
        cmp!(lcd_image_array, "LcdImageArray");
        cmp!(time_zone_mode, "TimeZoneMode");
        cmp!(time_zone_name, "TimeZoneName");
        cmp!(time_zone_value, "TimeZoneValue");
        cmp!(device_auto_update, "DeviceAutoUpdate");
        cmp!(disable_mic, "DisableMic");
        cmp!(color_temp, "ColorTemp");
        cmp!(gyrate_angle, "GyrateAngle");
        cmp!(high_light, "HighLight");
        cmp!(latitude, "Latitude");
        cmp!(longitude, "Longitude");
        cmp!(location_mode, "LocationMode");
        cmp!(location_city_id, "LocationCityId");
        cmp!(location_city_name, "LocationCityName");
        cmp!(mirror_flag, "MirrorFlag");
        cmp!(wind, "Wind");
        cmp!(white_balance_r, "WhiteBalanceR");
        cmp!(white_balance_g, "WhiteBalanceG");
        cmp!(white_balance_b, "WhiteBalanceB");
        changed
    }

    /// Whether this configuration is one the user would recognise as "normal".
    ///
    /// Flags the fields that were disturbed by experiments and should be restored.
    pub fn anomalies(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.time24_flag != 1 {
            out.push("Time24Flag");
        }
        if self.language != 1 {
            out.push("Language");
        }
        if self.temperature_mode != 0 {
            out.push("TemperatureMode");
        }
        if self.bluetooth_auto_connect != 1 {
            out.push("BluetoothAutoConnect");
        }
        if self.auto_power_off != 0 {
            out.push("AutoPowerOff");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_keeps_every_other_field() {
        let base = SysConf::default();
        let patched = base.patch(|c| c.time24_flag = 0);
        assert_eq!(patched.time24_flag, 0);
        assert_eq!(patched.diff(&base), vec!["Time24Flag"]);
        assert_eq!(base.time24_flag, 1, "original untouched");
    }

    #[test]
    fn json_emits_every_field() {
        let json = SysConf::default().to_json().unwrap();
        assert_eq!(json["Command"], "Sys/SetConf");
        // A partial body would silently wipe settings, so all 33 must be present.
        let object = json.as_object().unwrap();
        for field in [
            "AutoPowerOff",
            "BluetoothAutoConnect",
            "ColorTemp",
            "DateFormat",
            "DeviceAutoUpdate",
            "DisableMic",
            "GyrateAngle",
            "HighLight",
            "Language",
            "Latitude",
            "LcdImageArray",
            "LocationCityId",
            "LocationCityName",
            "LocationMode",
            "LockScreenTime",
            "Longitude",
            "MirrorFlag",
            "NotificationSound",
            "OnOffVolume",
            "ScreenProtection",
            "ShowGrid1632",
            "SoundEffectMode",
            "StartupFileId",
            "TemperatureMode",
            "Time24Flag",
            "TimeZoneMode",
            "TimeZoneName",
            "TimeZoneValue",
            "WhiteBalanceB",
            "WhiteBalanceG",
            "WhiteBalanceR",
            "Wind",
        ] {
            assert!(object.contains_key(field), "missing {field}");
        }
        assert_eq!(object.len(), 33, "32 fields plus Command");
    }

    #[test]
    fn round_trips_through_json() {
        let conf = SysConf::default();
        let json = conf.to_json().unwrap();
        let back = SysConf::from_json(&json).unwrap();
        assert_eq!(back, conf);
    }

    #[test]
    fn floats_are_not_widened_to_long_decimals() {
        // Regression: latitude/longitude were f32, and serde_json::to_value
        // widened them to f64, putting 31.15999984741211 on the wire instead of
        // 31.16. Caught by scripts/diff_core.py against the Python harness.
        let json = SysConf::default().to_json().unwrap();
        let text = serde_json::to_string(&json).unwrap();
        assert!(text.contains(r#""Latitude":31.16"#), "got {text}");
        assert!(text.contains(r#""Longitude":121.45"#), "got {text}");
        assert!(!text.contains("31.1599"), "f32 widening leaked");
        assert!(!text.contains("121.4499"), "f32 widening leaked");
    }

    #[test]
    fn lcd_image_array_has_five_slots() {
        let json = SysConf::default().to_json().unwrap();
        assert_eq!(
            json["LcdImageArray"].as_array().unwrap().len(),
            LCD_IMAGE_SLOTS
        );
    }

    #[test]
    fn diff_reports_only_changed_fields() {
        let base = SysConf::default();
        let changed = base.patch(|c| {
            c.temperature_mode = 1;
            c.lock_screen_time = 30;
        });
        let mut diff = changed.diff(&base);
        diff.sort_unstable();
        assert_eq!(diff, vec!["LockScreenTime", "TemperatureMode"]);
    }

    #[test]
    fn diff_is_symmetric_in_content() {
        let base = SysConf::default();
        let other = base.patch(|c| c.language = 2);
        assert_eq!(base.diff(&other), other.diff(&base));
    }

    #[test]
    fn default_config_has_no_anomalies() {
        assert!(SysConf::default().anomalies().is_empty());
    }

    #[test]
    fn anomalies_flag_disturbed_settings() {
        let disturbed = SysConf::default().patch(|c| {
            c.time24_flag = 0;
            c.temperature_mode = 1;
        });
        let mut found = disturbed.anomalies();
        found.sort_unstable();
        assert_eq!(found, vec!["TemperatureMode", "Time24Flag"]);
    }

    #[test]
    fn parsing_a_captured_payload_works() {
        // Field names as they appear on the wire.
        let captured = serde_json::json!({
            "Command": "Sys/SetConf",
            "AutoPowerOff": 0, "BluetoothAutoConnect": 1, "ColorTemp": 0,
            "DateFormat": 0, "DeviceAutoUpdate": 1, "DisableMic": 0,
            "GyrateAngle": 0, "HighLight": 0, "Language": 1,
            "Latitude": 31.16, "LcdImageArray": ["", "", "", "", ""],
            "LocationCityId": 0, "LocationCityName": "", "LocationMode": 0,
            "LockScreenTime": 600, "Longitude": 121.45, "MirrorFlag": 0,
            "NotificationSound": 0, "OnOffVolume": 1, "ScreenProtection": 0,
            "ShowGrid1632": 1, "SoundEffectMode": 1, "StartupFileId": "",
            "TemperatureMode": 0, "Time24Flag": 1, "TimeZoneMode": 0,
            "TimeZoneName": "Asia/Shanghai", "TimeZoneValue": "CST-8",
            "WhiteBalanceB": 100, "WhiteBalanceG": 100, "WhiteBalanceR": 100,
            "Wind": 0
        });
        let conf = SysConf::from_json(&captured).unwrap();
        assert_eq!(conf, SysConf::default());
    }

    #[test]
    fn rejects_payload_with_missing_fields() {
        let partial = serde_json::json!({"Command": "Sys/SetConf", "Time24Flag": 1});
        assert!(SysConf::from_json(&partial).is_err());
    }
}

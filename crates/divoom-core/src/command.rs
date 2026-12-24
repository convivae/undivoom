//! Command identifiers.
//!
//! Two layers exist: top-level commands (`cmd` byte in the frame) and the
//! `0xBD` "extern" sub-commands that are passed as the first payload byte.

/// Top-level command byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Command {
    /// `0x01` — JSON payload channel (`SPP_JSON`).
    Json = 0x01,
    /// `0x04` — acknowledgement frame sent by the device (`SPP_CHECK`).
    Check = 0x04,
    /// `0x05` — change mode.
    ChangeMode = 0x05,
    /// `0x07` — music control.
    Music = 0x07,
    /// `0x08` — set volume (`SPP_SET_VOL`).
    SetVolume = 0x08,
    /// `0x09` — read volume (`SPP_GET_VOL`).
    GetVolume = 0x09,
    /// `0x0A` — set play status.
    SetPlayStatus = 0x0A,
    /// `0x0B` — read play status.
    GetPlayStatus = 0x0B,
    /// `0x17` — enter game (`SPP_SEND_GAME_CTRL_INFO`).
    GameCtrl = 0x17,
    /// `0x18` — set system time (`SPP_SET_SYSTEM_TIME`).
    SetSystemTime = 0x18,
    /// `0x21` — game key up (`SPP_SEND_GAME_CTRL_KEY_UP_INFO`).
    GameKeyUp = 0x21,
    /// `0x1F` — power on/off schedule (`SPP_SET_POWER_ON_OFF`).
    PowerSchedule = 0x1F,
    /// `0x31` — read current panel brightness (`SPP_LIGHT_CURRENT_LEVEL`).
    GetBrightness = 0x31,
    /// `0x34` — sand paint control.
    SandPaint = 0x34,
    /// `0x45` — set box mode.
    SetBoxMode = 0x45,
    /// `0x46` — read box mode.
    GetBoxMode = 0x46,
    /// `0x56` — legacy binary timed plan.
    LegacyPlan = 0x56,
    /// `0x5D` — push weather (`SPP_SEND_NET_TEMP_INFO`).
    Weather = 0x5D,
    /// `0x6A` — sound-reactive "mixer" display (`炫音工厂`).
    ///
    /// Verified on hardware: `[00,00,01]` switches the panel to the mixer screen,
    /// `[00,00,00]` switches it back. The device sends **no acknowledgement**, so
    /// success is only visible on the panel.
    Mixer = 0x6A,
    /// `0x71` — read tool state (`SPP_GET_TOOL_INFO`).
    GetTool = 0x71,
    /// `0x72` — write tool state (`SPP_SET_TOOL_INFO`).
    SetTool = 0x72,
    /// `0x74` — set system brightness.
    SetSystemBright = 0x74,
    /// `0x7E` — leave-message GIF.
    LeaveMessage = 0x7E,
    /// `0x8B` — Zstandard display file (`SPP_NEW_GIF_2020`).
    Display = 0x8B,
    /// `0x8C` — custom clock-face slot write (`SPP_APP_NEW_USER_DEFINE2020`).
    ///
    /// Carries the same encoded blob as [`Command::Display`], but the start
    /// frame names a persistent `slot` and the transfer ends with `0x02`.
    /// This is a legacy path; MiniToo's App uses `Channel/SetCustom` + `BD 30`
    /// + [`Command::ServerFile`] instead.
    CustomFace = 0x8C,
    /// `0x8F` — album photo (`SPP_LOCAL_PICTURE`).
    AlbumPhoto = 0x8F,
    /// `0x9F` — hot pause file send (`SPP_HOT_PAUSE_FILE_SEND`).
    HotPause = 0x9F,
    /// `0xBE` — transfer a file requested by the device (`SPP_SECOND_SEND_SERVER_FILE_INFO`).
    ///
    /// Used by 温馨留言 to deliver the AAC recording named by a `BD 29`
    /// request. The start frame carries the file length and the server file id;
    /// data frames carry 256-byte chunks. There is no end frame.
    ServerFile = 0xBE,
    /// `0xA0` — game list enter/exit.
    ///
    /// `[01,01]` when the game list opens, `[00,00]` when it closes. The device
    /// acknowledges with an empty payload. Starting a specific game is
    /// [`Command::GameCtrl`] instead.
    GameList = 0xA0,
    /// `0xBD` — extern command container (`SPP_DIVOOM_EXTERN_CMD`).
    Ext = 0xBD,
}

impl Command {
    /// The raw command byte.
    pub fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Sub-command of [`Command::Ext`] (`0xBD`), carried as the first payload byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Ext {
    /// `0x13` — set GIF type; the device also uses it to advertise pacing hints.
    SetGifType = 0x13,
    /// `0x23` — set screen direction (unsupported on MiniToo).
    SetScreenDir = 0x23,
    /// `0x24` — set screen mirror (unsupported on MiniToo).
    SetScreenMirror = 0x24,
    /// `0x2A` — read the current clock id.
    GetClockId = 0x2A,
    /// `0x2B` — device info sync; makes the device push its JSON requests.
    GetDeviceInfo = 0x2B,
    /// `0x2D` — circular `0x8B` variant (untested).
    Circular = 0x2D,
    /// `0x29` — device requests a normal file by server id (`BD 29 <len:u8> <id>`).
    GetNormalFileInfo = 0x29,
    /// `0x2F` — screen on/off/query.
    ScreenCtrl = 0x2F,
    /// `0x30` — device requests a Zstandard display file by server id
    /// (`BD 30 <idLen:u8> <fileId>`), used by custom animations.
    GetZstdDecodeFileInfo = 0x30,
    /// `0x31` — pre-start a display transfer.
    SendGifStart = 0x31,
    /// `0x34` — set volume (extern variant).
    SetVolume = 0x34,
    /// `0x35` — read volume (extern variant).
    GetVolume = 0x35,
    /// `0x36` — toggle music play/pause.
    MusicPlayPause = 0x36,
}

impl Ext {
    /// The raw sub-command byte.
    pub fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Screen power state for [`Ext::ScreenCtrl`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum ScreenState {
    /// Turn the panel off.
    Off = 0x00,
    /// Turn the panel on.
    On = 0x01,
    /// Ask for the current state.
    Query = 0x02,
}

impl ScreenState {
    /// The raw byte sent to the device.
    pub fn as_u8(self) -> u8 {
        self as u8
    }
}

/// Commands that must never be sent.
///
/// These are destructive or have unclear semantics; see `AGENTS.md`.
pub mod forbidden {
    /// Firmware upgrade commands — risk of bricking.
    pub const FIRMWARE: [u8; 4] = [0x93, 0x94, 0x95, 0x96];
    /// `BD 2C` — format internal storage.
    pub const FORMAT: u8 = 0x2C;
    /// `BD 25` — clear system config (semantics not fully confirmed).
    pub const CLEAR_CONFIG: u8 = 0x25;
    /// `0xAF 01` — absent from the App connection sequence; once linked to a black screen.
    pub const CONNECTED_FLAG: u8 = 0xAF;
    /// `0x1E` — never produced a useful reply.
    pub const DEVICE_TO_APP_GIF: u8 = 0x1E;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_bytes_match_capture() {
        assert_eq!(Command::Json.as_u8(), 0x01);
        assert_eq!(Command::Check.as_u8(), 0x04);
        assert_eq!(Command::SetVolume.as_u8(), 0x08);
        assert_eq!(Command::GetVolume.as_u8(), 0x09);
        assert_eq!(Command::GetBrightness.as_u8(), 0x31);
        assert_eq!(Command::Display.as_u8(), 0x8B);
        assert_eq!(Command::AlbumPhoto.as_u8(), 0x8F);
        assert_eq!(Command::GetTool.as_u8(), 0x71);
        assert_eq!(Command::SetTool.as_u8(), 0x72);
        assert_eq!(Command::Ext.as_u8(), 0xBD);
    }

    #[test]
    fn ext_bytes_match_capture() {
        assert_eq!(Ext::GetClockId.as_u8(), 0x2A);
        assert_eq!(Ext::GetDeviceInfo.as_u8(), 0x2B);
        assert_eq!(Ext::ScreenCtrl.as_u8(), 0x2F);
        assert_eq!(Ext::SendGifStart.as_u8(), 0x31);
    }
}

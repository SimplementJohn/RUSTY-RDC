//! Typed settings: exactly what the launcher and its dialogs show.

use crate::Document;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplaySize {
    FullScreen,
    Fixed { width: u16, height: u16 },
}

/// `session bpp`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorDepth {
    High15,
    High16,
    True24,
    Highest32,
}

/// `audiomode`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioPlayback {
    ThisComputer,
    RemoteComputer,
    Never,
}

/// `audiocapturemode`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioCapture {
    Never,
    ThisComputer,
}

/// `audioqualitymode`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AudioQuality {
    Dynamic,
    Medium,
    High,
}

/// `keyboardhook`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardHook {
    ThisComputer,
    RemoteComputer,
    FullScreenOnly,
}

/// `connection type`, with `networkautodetect` for [`ConnectionSpeed::AutoDetect`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConnectionSpeed {
    Modem,
    LowBroadband,
    Satellite,
    HighBroadband,
    Wan,
    Lan,
    AutoDetect,
}

/// `authentication level`: what to do when the server cannot be verified.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Authentication {
    /// 0
    ConnectWithoutWarning,
    /// 1
    DoNotConnect,
    /// 2, the default. 3 (nothing required) is read as this one, the safe side.
    Warn,
}

/// The six visual options of the Experience tab, positive sense (`disable wallpaper:i:1` is `wallpaper: false`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Experience {
    pub wallpaper: bool,
    pub font_smoothing: bool,
    pub desktop_composition: bool,
    pub window_drag: bool,
    pub menu_animations: bool,
    pub themes: bool,
}

/// `drivestoredirect`
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Drives {
    /// `*`: every drive, present and future.
    pub all: bool,
    /// `DynamicDrives`: drives plugged in later.
    pub dynamic: bool,
    pub letters: Vec<char>,
}

/// `gatewayusagemethod` as the gateway dialog shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GatewayUsage {
    /// Detect gateway settings automatically.
    Automatic,
    /// Use the named server. `bypass_local` tries a direct connection first.
    Use {
        bypass_local: bool,
    },
    Never,
}

/// `gatewaycredentialssource`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GatewayLogon {
    AskPassword,
    SmartCard,
    SelectLater,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gateway {
    pub usage: GatewayUsage,
    pub host: String,
    pub logon: GatewayLogon,
    /// `promptcredentialonce`
    pub share_credentials: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// `full address`, possibly `host:port`.
    pub address: String,
    pub username: String,
    pub always_ask_credentials: bool,

    pub display: DisplaySize,
    pub all_monitors: bool,
    pub color_depth: ColorDepth,
    pub connection_bar: bool,

    pub audio_playback: AudioPlayback,
    pub audio_capture: AudioCapture,
    pub audio_quality: AudioQuality,
    pub keyboard: KeyboardHook,
    pub printers: bool,
    pub clipboard: bool,
    pub smart_cards: bool,
    pub webauthn: bool,
    pub ports: bool,
    pub drives: Drives,

    pub speed: ConnectionSpeed,
    pub experience: Experience,
    pub bitmap_cache: bool,
    pub reconnect: bool,

    pub authentication: Authentication,
    pub gateway: Gateway,
    /// `enablerdsaadauth`
    pub web_account: bool,
}

impl Default for Settings {
    /// The defaults of a fresh mstsc profile.
    fn default() -> Self {
        Self {
            address: String::new(),
            username: String::new(),
            always_ask_credentials: false,
            display: DisplaySize::FullScreen,
            all_monitors: false,
            color_depth: ColorDepth::Highest32,
            connection_bar: true,
            audio_playback: AudioPlayback::ThisComputer,
            audio_capture: AudioCapture::Never,
            audio_quality: AudioQuality::Dynamic,
            keyboard: KeyboardHook::FullScreenOnly,
            printers: true,
            clipboard: true,
            smart_cards: true,
            webauthn: true,
            ports: false,
            drives: Drives::default(),
            speed: ConnectionSpeed::AutoDetect,
            experience: ConnectionSpeed::AutoDetect.preset(),
            bitmap_cache: true,
            reconnect: true,
            authentication: Authentication::Warn,
            gateway: Gateway {
                usage: GatewayUsage::Automatic,
                host: String::new(),
                logon: GatewayLogon::AskPassword,
                share_credentials: true,
            },
            web_account: false,
        }
    }
}

impl ConnectionSpeed {
    /// The options mstsc ticks when this speed is chosen.
    pub fn preset(self) -> Experience {
        let all = Experience {
            wallpaper: true,
            font_smoothing: true,
            desktop_composition: true,
            window_drag: true,
            menu_animations: true,
            themes: true,
        };
        let none = Experience {
            wallpaper: false,
            font_smoothing: false,
            desktop_composition: false,
            window_drag: false,
            menu_animations: false,
            themes: false,
        };
        match self {
            Self::Modem => none,
            Self::LowBroadband => Experience { themes: true, ..none },
            Self::Satellite | Self::HighBroadband => Experience {
                themes: true,
                desktop_composition: true,
                ..none
            },
            Self::Wan | Self::Lan | Self::AutoDetect => all,
        }
    }
}

impl Settings {
    /// Missing or invalid keys take the default.
    pub fn from_document(_document: &Document) -> Self {
        todo!()
    }

    /// Writes every setting into `document`, leaving the keys this type does not know.
    pub fn apply_to(&self, _document: &mut Document) {
        todo!()
    }
}

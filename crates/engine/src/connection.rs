//! From a [`Request`] to the `ironrdp-client` configuration.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ironrdp::displaycontrol::pdu::{DeviceScaleFactor, DisplayControlMonitorLayout, MonitorLayoutEntry};
use ironrdp::pdu::gcc::{
    ClientMonitorData, ClientMonitorExtendedData, ConnectionType, ExtendedMonitorInfo, Monitor, MonitorFlags,
    MonitorOrientation,
};
use ironrdp::pdu::rdp::capability_sets::MajorPlatformType;
use ironrdp::pdu::rdp::client_info::PerformanceFlags;
use ironrdp_cfg::{AudioMode, DriveRedirection, RemoteGuardMode};
use ironrdp_client::config::{AudioQualityMode, ClipboardType, Config, ConfigBuilder, TransportKind};
use ironrdp_client::rdp::RdpInputEvent;
use ironrdp_propertyset::PropertySet;
use ironrdp_tls::{CertificateValidation, CertificateValidationCallback};
use rdpfile::{
    AudioCapture, AudioPlayback, AudioQuality, ColorDepth, ConnectionSpeed, Document, Drives, Experience, Value,
};

use crate::route::Route;
use crate::{Desktop, DesktopMonitor, Request, RequestError};

/// What mstsc does without `autoreconnect max retries`.
const DEFAULT_RECONNECTS: u32 = 20;

/// One unanswered address must not hide the next one, or the gateway, for as long as Windows waits.
const TCP_TIMEOUT: Duration = Duration::from_secs(10);

/// The library's own limit would count the time the user spends reading a certificate. The session watches the
/// connection itself, and stops its clock meanwhile.
const LIBRARY_TIMEOUT: Duration = Duration::from_secs(24 * 60 * 60);

/// Sent to the server, which only shows it in its logs: the build that introduced the protocol level we speak.
const CLIENT_BUILD: u32 = 22621;

/// Keys [`rdpfile::Settings`] does not model and that `ironrdp-client` understands. Nothing else of the file reaches
/// it: some of its own keys would replace the transport or turn its security off.
const PASSED_ON: &[&str] = &[
    "alternate shell",
    "compression",
    "enablecredsspsupport",
    "kdcproxyname",
    "kdcproxyurl",
    "loadbalanceinfo",
    "shell working directory",
    "use redirection server name",
    "videoplaybackmode",
];

/// Refuses what would connect somewhere else, or otherwise, than the file asks.
pub(crate) fn check_supported(request: &Request) -> Result<(), RequestError> {
    let document = &request.document;
    let enabled = |key| document.int(key).is_some_and(|value| value != 0);
    let filled = |key| document.str(key).is_some_and(|value| !value.trim().is_empty());

    if request.settings.web_account || enabled("enablerdsaadauth") {
        return Err(RequestError::WebAccountUnavailable);
    }
    if enabled("remoteapplicationmode") {
        return Err(RequestError::Unsupported("remoteapplicationmode"));
    }
    if enabled("gatewaybrokeringtype") {
        return Err(RequestError::Unsupported("gatewaybrokeringtype"));
    }
    if filled("pcb") {
        return Err(RequestError::Unsupported("pcb"));
    }
    if document.int("negotiate security layer") == Some(0) {
        return Err(RequestError::Unsupported("negotiate security layer"));
    }
    if request.restricted_admin && request.remote_guard {
        return Err(RequestError::Unsupported(
            "restrictedAdmin and remoteGuard exclude each other",
        ));
    }
    if request.sign_in.is_none() {
        return Err(RequestError::Unsupported(
            if request.remote_guard || request.restricted_admin {
                "the Windows session's own sign-in"
            } else {
                "connecting without a user name"
            },
        ));
    }
    // mstsc connects without these devices too when it cannot redirect them.
    for key in ["camerastoredirect", "devicestoredirect", "usbdevicestoredirect"] {
        if filled(key) {
            log::warn!("{key} is not supported: these devices are not redirected");
        }
    }
    if enabled("redirectlocation") {
        log::warn!("redirectlocation is not supported: the location is not redirected");
    }
    Ok(())
}

/// How many times a lost session is resumed. `None`: never.
pub(crate) fn reconnects(request: &Request) -> Option<u32> {
    // IronRDP refuses to resume a session that delegated no credentials.
    if !request.settings.reconnect || request.remote_guard {
        return None;
    }
    let asked = request.document.int("autoreconnect max retries");
    let maximum = asked.and_then(|retries| u32::try_from(retries).ok());
    Some(maximum.map_or(DEFAULT_RECONNECTS, |maximum| maximum.min(200)))
}

/// `clipboard`: whether the clipboard could be opened, when the settings ask for it.
pub(crate) fn config(
    request: &Request,
    route: &Route,
    clipboard: bool,
    certificate: CertificateValidationCallback,
) -> Result<Config, RequestError> {
    let settings = &request.settings;
    let sign_in = request
        .sign_in
        .as_ref()
        .ok_or(RequestError::Unsupported("connecting without a user name"))?;
    let (domain, username) = split_username(&sign_in.username);
    let domain = domain.or_else(|| {
        let domain = request.document.str("domain").filter(|domain| !domain.is_empty())?;
        (!username.contains('@')).then_some(domain)
    });

    let mut builder = ConfigBuilder::from_property_set(&properties(&request.document))?
        // Security. The callback only hears about certificates Windows does not trust.
        .with_certificate_validation(CertificateValidation::Strict)
        .with_certificate_validation_callback(certificate)
        .with_tcp_connect_attempt_timeout(TCP_TIMEOUT)
        .with_connection_timeout(LIBRARY_TIMEOUT)
        .with_destination(route.server.clone())
        .with_username(username)
        .with_password(sign_in.password.as_str())
        // Without it, a server that does not ask for NLA shows its own sign-in screen.
        .with_autologon(true)
        .with_administrative_session(request.admin)
        .with_restricted_admin(request.restricted_admin)
        // Client.
        .with_client_build(CLIENT_BUILD)
        .with_client_dir("C:\\")
        .with_client_name(computer_name().unwrap_or_else(|| "RUSTY-RDC".into()))
        .with_platform(MajorPlatformType::WINDOWS)
        .with_keyboard_layout(keyboard_layout())
        // Display.
        .with_color_depth(match settings.color_depth {
            ColorDepth::High15 | ColorDepth::High16 => 16,
            ColorDepth::True24 | ColorDepth::Highest32 => 32,
        })
        .with_performance_flags(performance_flags(settings.experience))
        .with_connection_type(match settings.speed {
            ConnectionSpeed::Modem => ConnectionType::Modem,
            ConnectionSpeed::LowBroadband => ConnectionType::BroadbandLow,
            ConnectionSpeed::Satellite => ConnectionType::Satellite,
            ConnectionSpeed::HighBroadband => ConnectionType::BroadbandHigh,
            ConnectionSpeed::Wan => ConnectionType::Wan,
            ConnectionSpeed::Lan => ConnectionType::Lan,
            ConnectionSpeed::AutoDetect => ConnectionType::Autodetect,
        })
        .with_egfx_persistent_cache(if settings.bitmap_cache && !request.public {
            bitmap_cache()
        } else {
            None
        })
        // Sound.
        .with_audio_mode(match settings.audio_playback {
            AudioPlayback::ThisComputer => AudioMode::RedirectToClient,
            AudioPlayback::RemoteComputer => AudioMode::PlayOnServer,
            AudioPlayback::Never => AudioMode::Disabled,
        })
        .with_audio_quality_mode(match settings.audio_quality {
            AudioQuality::Dynamic => AudioQualityMode::Dynamic,
            AudioQuality::Medium => AudioQualityMode::Medium,
            AudioQuality::High => AudioQualityMode::High,
        })
        .with_audio_capture(settings.audio_capture == AudioCapture::ThisComputer)
        // Devices.
        .with_clipboard(if clipboard {
            ClipboardType::Enable
        } else {
            ClipboardType::Disable
        })
        .with_drive_redirection(drives(&settings.drives))
        .with_printers(settings.printers)
        .with_easy_print(settings.printers)
        .with_ports(settings.ports)
        .with_smartcard(settings.smart_cards)
        .with_webauthn(settings.webauthn);

    if let Some(domain) = domain {
        builder = builder.with_domain(domain);
    }
    if request.remote_guard {
        builder = builder.with_remote_guard_mode(RemoteGuardMode::Negotiate);
    }
    builder = match &route.gateway {
        Some(gateway) => builder
            .with_transport(TransportKind::Gateway {
                endpoint: gateway.endpoint.clone(),
                prefer_direct: gateway.prefer_direct,
            })
            .with_gateway_username(&gateway.sign_in.username)
            .with_gateway_password(gateway.sign_in.password.as_str()),
        None => builder
            .with_transport(TransportKind::Direct)
            // Its certificate goes through the same checks as the one of TCP.
            .with_udp_transport(request.udp),
    };
    Ok(with_desktop(builder, &request.desktop)?.build()?)
}

/// The passwords a file may carry are not on the list, so they stop here.
fn properties(document: &Document) -> PropertySet {
    let mut properties = PropertySet::new();
    for key in PASSED_ON {
        match document.get(key) {
            Some(Value::Int(value)) => _ = properties.insert(*key, *value),
            // mstsc writes unused keys with no value.
            Some(Value::Str(value)) if !value.is_empty() => _ = properties.insert(*key, value.as_str()),
            _ => {}
        }
    }
    properties
}

fn split_username(username: &str) -> (Option<&str>, &str) {
    match username.split_once('\\') {
        Some((domain, username)) if !domain.is_empty() => (Some(domain), username),
        Some((_, username)) => (None, username),
        None => (None, username),
    }
}

fn performance_flags(experience: Experience) -> PerformanceFlags {
    let mut flags = PerformanceFlags::empty();
    flags.set(PerformanceFlags::DISABLE_WALLPAPER, !experience.wallpaper);
    flags.set(PerformanceFlags::DISABLE_FULLWINDOWDRAG, !experience.window_drag);
    flags.set(PerformanceFlags::DISABLE_MENUANIMATIONS, !experience.menu_animations);
    flags.set(PerformanceFlags::DISABLE_THEMING, !experience.themes);
    flags.set(PerformanceFlags::ENABLE_FONT_SMOOTHING, experience.font_smoothing);
    flags.set(
        PerformanceFlags::ENABLE_DESKTOP_COMPOSITION,
        experience.desktop_composition,
    );
    flags
}

pub(crate) fn drives(drives: &Drives) -> DriveRedirection {
    if drives.all {
        return DriveRedirection::all();
    }
    let letters: Vec<_> = drives
        .letters
        .iter()
        .filter(|letter| letter.is_ascii_alphabetic())
        .map(|letter| format!("{letter}:"))
        .collect();
    DriveRedirection::parse(&letters.join(";")).with_dynamic(drives.dynamic)
}

/// The library writes its cache beside the old one first. A program that ends meanwhile leaves that file behind.
pub(crate) fn clean_bitmap_cache() {
    if let Some(cache) = bitmap_cache() {
        clean_beside(&cache, Duration::from_secs(60 * 60));
    }
}

/// `age`: younger files may be in use, by another session.
fn clean_beside(cache: &Path, age: Duration) {
    let (Some(folder), Some(name)) = (cache.parent(), cache.file_name().and_then(|name| name.to_str())) else {
        return;
    };
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let file = entry.file_name();
        let is_left_over = file
            .to_str()
            .and_then(|file| file.strip_prefix(name)?.strip_prefix('.')?.strip_suffix(".tmp"))
            .is_some();
        let modified = entry.metadata().and_then(|data| data.modified());
        let is_old = modified.is_ok_and(|modified| modified.elapsed().is_ok_and(|elapsed| elapsed >= age));
        if is_left_over && is_old {
            _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(target_os = "linux")]
fn bitmap_cache() -> Option<PathBuf> {
    let absolute = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let cache = absolute("XDG_CACHE_HOME").or_else(|| Some(absolute("HOME")?.join(".cache")))?;
    Some(cache.join("rusty-rdc").join("bitmap-cache.bin"))
}

fn computer_name() -> Option<String> {
    #[cfg(windows)]
    return std::env::var("COMPUTERNAME").ok();
    #[cfg(target_os = "linux")]
    {
        // Without its domain, as Windows gives it.
        let name = std::fs::read_to_string("/proc/sys/kernel/hostname").ok()?;
        let name = name.trim().split('.').next()?.to_owned();
        (!name.is_empty()).then_some(name)
    }
}

#[cfg(windows)]
fn bitmap_cache() -> Option<PathBuf> {
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(local.join("RustyRDC").join("bitmap-cache.bin"))
}

#[cfg(target_os = "linux")]
static KEYBOARD_LAYOUT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x0409);

/// With the number Windows gives it. For the connections to come: only the program can ask the X server.
#[cfg(target_os = "linux")]
pub fn set_keyboard_layout(layout: u32) {
    KEYBOARD_LAYOUT.store(layout, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(target_os = "linux")]
fn keyboard_layout() -> u32 {
    KEYBOARD_LAYOUT.load(std::sync::atomic::Ordering::Relaxed)
}

#[cfg(windows)]
fn keyboard_layout() -> u32 {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutNameW;
    let mut name = [0; 9];
    // SAFETY: the buffer has the KL_NAMELENGTH characters the function writes, terminator included.
    if unsafe { GetKeyboardLayoutNameW(&mut name) }.is_err() {
        return 0;
    }
    u32::from_str_radix(&String::from_utf16_lossy(&name[..8]), 16).unwrap_or(0)
}

/// What the protocol allows: an even width, and 200 to 8192 pixels each way.
pub(crate) fn valid_size(width: u32, height: u32) -> (u16, u16) {
    let side = |length: u32| length.clamp(200, 8192) as u16;
    (side(width) & !1, side(height))
}

pub(crate) fn valid_scale(scale: u32) -> u32 {
    scale.clamp(100, 500)
}

/// The three steps the protocol knows for the scale of a device.
fn device_scale(scale: u32) -> u32 {
    match scale {
        180.. => 180,
        140.. => 140,
        _ => 100,
    }
}

fn with_desktop(builder: ConfigBuilder, desktop: &Desktop) -> Result<ConfigBuilder, RequestError> {
    match desktop {
        Desktop::Single { width, height, scale } => {
            let (width, height) = valid_size((*width).into(), (*height).into());
            let scale = valid_scale(*scale);
            Ok(builder
                .with_desktop_width(width)
                .with_desktop_height(height)
                .with_desktop_scale_factor(scale)
                .with_device_scale_factor(device_scale(scale)))
        }
        Desktop::Monitors(monitors) => with_monitors(builder, monitors),
    }
}

fn with_monitors(builder: ConfigBuilder, monitors: &[DesktopMonitor]) -> Result<ConfigBuilder, RequestError> {
    let edges = |low: fn(&DesktopMonitor) -> i32, length: fn(&DesktopMonitor) -> u32| {
        let start = monitors.iter().map(low).min()?;
        let end = monitors
            .iter()
            .map(|monitor| low(monitor).saturating_add_unsigned(length(monitor)))
            .max()?;
        u16::try_from(end - start).ok()
    };
    let (Some(width), Some(height), Some(primary)) = (
        edges(|monitor| monitor.left, |monitor| monitor.width),
        edges(|monitor| monitor.top, |monitor| monitor.height),
        monitors.iter().find(|monitor| monitor.primary),
    ) else {
        return Err(anyhow::anyhow!("invalid monitor layout").into());
    };
    let scale = valid_scale(primary.scale);

    let layout = monitors
        .iter()
        .map(|monitor| Monitor {
            left: monitor.left,
            top: monitor.top,
            // The protocol counts the last pixel in.
            right: monitor.left.saturating_add_unsigned(monitor.width) - 1,
            bottom: monitor.top.saturating_add_unsigned(monitor.height) - 1,
            flags: if monitor.primary {
                MonitorFlags::PRIMARY
            } else {
                MonitorFlags::empty()
            },
        })
        .collect();
    let extended = monitors
        .iter()
        .map(|monitor| ExtendedMonitorInfo {
            // Zero: unknown.
            physical_width: 0,
            physical_height: 0,
            orientation: MonitorOrientation::Landscape,
            desktop_scale_factor: valid_scale(monitor.scale),
            device_scale_factor: device_scale(monitor.scale),
        })
        .collect();
    Ok(builder
        .with_desktop_width(width)
        .with_desktop_height(height)
        .with_desktop_scale_factor(scale)
        .with_device_scale_factor(device_scale(scale))
        .with_monitor_layout(ClientMonitorData { monitors: layout })
        .with_monitor_extended_layout(ClientMonitorExtendedData {
            extended_monitors_info: extended,
        }))
}

/// For a session that is running.
pub(crate) fn layout_change(desktop: &Desktop) -> anyhow::Result<RdpInputEvent> {
    let monitors = match desktop {
        Desktop::Single { width, height, scale } => {
            return Ok(RdpInputEvent::Resize {
                width: *width,
                height: *height,
                scale_factor: *scale,
                physical_size: None,
            });
        }
        Desktop::Monitors(monitors) => monitors,
    };
    let entries = monitors.iter().map(|monitor| {
        let entry = if monitor.primary {
            MonitorLayoutEntry::new_primary(monitor.width, monitor.height)
        } else {
            MonitorLayoutEntry::new_secondary(monitor.width, monitor.height)
        }?;
        let scale = valid_scale(monitor.scale);
        entry
            .with_position(monitor.left, monitor.top)?
            .with_device_scale_factor(DeviceScaleFactor::from_desktop_scale_factor(scale))
            .with_desktop_scale_factor(scale)
    });
    let entries = entries.collect::<Result<Vec<_>, _>>()?;
    Ok(RdpInputEvent::MonitorLayout(DisplayControlMonitorLayout::new(
        &entries,
    )?))
}

#[cfg(test)]
mod tests;

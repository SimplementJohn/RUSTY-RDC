use std::sync::Arc;

use ironrdp_client::config::Transport;
use rdpfile::{Gateway, GatewayLogon, GatewayUsage, Settings};
use zeroize::Zeroizing;

use super::*;
use crate::SignIn;

fn sign_in(username: &str) -> SignIn {
    SignIn {
        username: username.into(),
        password: Zeroizing::new("demo-only".into()),
    }
}

fn request() -> Request {
    Request {
        settings: Settings {
            address: "srv.example".into(),
            ..Settings::default()
        },
        document: Document::default(),
        sign_in: Some(sign_in("demo")),
        gateway_sign_in: None,
        desktop: Desktop::Single {
            width: 1281,
            height: 720,
            scale: 150,
        },
        admin: false,
        public: false,
        restricted_admin: false,
        remote_guard: false,
        udp: true,
    }
}

fn built(request: &Request) -> Config {
    check_supported(request).unwrap();
    config(request, &Route::new(request).unwrap(), true, Arc::new(|_, _, _| false)).unwrap()
}

fn unsupported(change: impl FnOnce(&mut Request)) -> bool {
    let mut request = request();
    change(&mut request);
    matches!(check_supported(&request), Err(RequestError::Unsupported(_)))
}

#[test]
fn what_would_connect_otherwise_than_asked_is_refused() {
    for (key, value) in [
        ("remoteapplicationmode", Value::Int(1)),
        ("gatewaybrokeringtype", Value::Int(1)),
        ("negotiate security layer", Value::Int(0)),
        ("pcb", Value::Str("blob".into())),
    ] {
        assert!(unsupported(|request| request.document.set(key, value)), "{key}");
    }
    assert!(unsupported(|request| request.sign_in = None));
    assert!(unsupported(|request| {
        request.restricted_admin = true;
        request.remote_guard = true;
    }));
    // What mstsc writes in every file.
    let mut ordinary = request();
    ordinary.document.set("remoteapplicationmode", Value::Int(0));
    ordinary.document.set("gatewaybrokeringtype", Value::Int(0));
    ordinary.document.set("negotiate security layer", Value::Int(1));
    assert!(check_supported(&ordinary).is_ok());
}

#[test]
fn a_web_account_needs_a_registration() {
    let mut by_setting = request();
    by_setting.settings.web_account = true;
    let mut by_key = request();
    by_key.document.set("enablerdsaadauth", Value::Int(1));
    for request in [by_setting, by_key] {
        assert!(matches!(
            check_supported(&request),
            Err(RequestError::WebAccountUnavailable)
        ));
    }
}

#[test]
fn certificates_are_always_checked() {
    let mut request = request();
    request.settings.authentication = rdpfile::Authentication::ConnectWithoutWarning;
    let config = built(&request);
    assert_eq!(config.certificate_validation(), CertificateValidation::Strict);
    assert!(config.certificate_validation_callback().is_some());
    assert!(!config.connector().enable_standard_rdp_security);
}

#[test]
fn passwords_and_transports_of_a_file_are_left_out() {
    let mut request = request();
    for key in [
        "ClearTextPassword",
        "password 51",
        "gatewaypassword",
        "ironrdp_transport",
    ] {
        request.document.set(key, Value::Str("from-the-file".into()));
    }
    request.document.set("alternate shell", Value::Str("app.exe".into()));
    request.document.set("loadbalanceinfo", Value::Str("tsv://farm".into()));
    let config = built(&request);
    assert!(!format!("{:?}", config.properties()).contains("from-the-file"));
    assert!(!format!("{:?}", config.properties()).contains("demo-only"));
    assert_eq!(config.connector().alternate_shell, "app.exe");
    assert_eq!(config.load_balance_info(), Some("tsv://farm"));
    assert!(matches!(config.transport(), Transport::Direct));
}

#[test]
fn a_domain_comes_from_the_user_name_or_the_file() {
    let domain = |username: &str| {
        let mut request = request();
        request.sign_in = Some(sign_in(username));
        request.document.set("domain", Value::Str("FILE".into()));
        built(&request).connector().domain.clone()
    };
    assert_eq!(domain("CORP\\demo").as_deref(), Some("CORP"));
    assert_eq!(domain("demo").as_deref(), Some("FILE"));
    assert_eq!(domain("demo@corp.example"), None);
}

#[test]
fn sound_and_devices_follow_the_settings() {
    let mut request = request();
    request.settings.audio_playback = AudioPlayback::Never;
    request.settings.audio_capture = AudioCapture::ThisComputer;
    request.settings.audio_quality = AudioQuality::High;
    request.settings.printers = false;
    request.settings.ports = true;
    request.settings.smart_cards = false;
    request.settings.webauthn = false;
    request.settings.drives.letters = vec!['C'];
    let config = built(&request);
    let channels = config.channels();
    assert!(!channels.sound && channels.audio_capture);
    assert_eq!(config.audio_quality_mode(), AudioQualityMode::High);
    assert!(channels.rdpdr.ports && !channels.rdpdr.printers && !channels.rdpdr.smartcard);
    assert!(!channels.webauthn && !channels.easy_print);
    assert!(channels.rdpdr.drives.letters().eq(['C']));
    assert!(!channels.rdpdr.drives.redirects_all() && !channels.rdpdr.drives.redirects_dynamic());
}

#[test]
fn nothing_is_cached_on_disk_in_public_mode() {
    let mut request = request();
    assert!(built(&request).channels().egfx_persistent_cache.is_some());
    request.public = true;
    assert!(built(&request).channels().egfx_persistent_cache.is_none());
    request.public = false;
    request.settings.bitmap_cache = false;
    assert!(built(&request).channels().egfx_persistent_cache.is_none());
}

#[test]
fn experience_and_speed_reach_the_server() {
    let mut request = request();
    request.settings.speed = ConnectionSpeed::Modem;
    request.settings.experience = Experience {
        font_smoothing: true,
        ..ConnectionSpeed::Modem.preset()
    };
    let config = built(&request);
    assert_eq!(config.connector().connection_type, ConnectionType::Modem);
    assert_eq!(
        config.connector().performance_flags,
        PerformanceFlags::DISABLE_WALLPAPER
            | PerformanceFlags::DISABLE_FULLWINDOWDRAG
            | PerformanceFlags::DISABLE_MENUANIMATIONS
            | PerformanceFlags::DISABLE_THEMING
            | PerformanceFlags::ENABLE_FONT_SMOOTHING
    );
}

#[test]
fn the_desktop_has_an_even_width_and_a_known_scale() {
    let config = built(&request());
    let connector = config.connector();
    assert_eq!(
        (connector.desktop_size.width, connector.desktop_size.height),
        (1280, 720)
    );
    assert_eq!(connector.desktop_scale_factor, 150);
    assert_eq!(connector.device_scale_factor, Some(140));
    assert_eq!(valid_size(1, 9000), (200, 8192));
}

#[test]
fn several_monitors_make_one_desktop() {
    let monitor = |left, top, width, height, primary| DesktopMonitor {
        left,
        top,
        width,
        height,
        primary,
        scale: 100,
    };
    let mut request = request();
    request.desktop = Desktop::Monitors(vec![
        monitor(-1280, 100, 1280, 720, false),
        monitor(0, 0, 1920, 1080, true),
    ]);
    let config = built(&request);
    let connector = config.connector();
    assert_eq!(
        (connector.desktop_size.width, connector.desktop_size.height),
        (3200, 1080)
    );
    let monitors = &connector.monitor_layout.as_ref().unwrap().monitors;
    assert_eq!(
        (monitors[0].left, monitors[0].right, monitors[0].bottom),
        (-1280, -1, 819)
    );
    assert_eq!(monitors[1].flags, MonitorFlags::PRIMARY);

    request.desktop = Desktop::Monitors(Vec::new());
    let route = Route::new(&request).unwrap();
    assert!(config_fails(&request, &route));
}

fn config_fails(request: &Request, route: &Route) -> bool {
    config(request, route, true, Arc::new(|_, _, _| false)).is_err()
}

#[test]
fn the_gateway_has_its_own_or_the_shared_account() {
    let gateway = |share_credentials| Gateway {
        usage: GatewayUsage::Use { bypass_local: true },
        host: "gateway.example".into(),
        logon: GatewayLogon::AskPassword,
        share_credentials,
    };
    let used = |request: &Request| match built(request).transport() {
        Transport::Gateway(gateway) => (gateway.username.clone(), gateway.prefer_direct),
        _ => panic!("no gateway"),
    };
    let mut request = request();
    request.settings.gateway = gateway(true);
    assert_eq!(used(&request), ("demo".into(), true));
    request.gateway_sign_in = Some(sign_in("CORP\\gateway"));
    assert_eq!(used(&request), ("CORP\\gateway".into(), true));
    // The computer's password is not sent to a gateway that should not get it.
    request.settings.gateway = gateway(false);
    request.gateway_sign_in = None;
    assert!(Route::new(&request).is_err());
}

#[test]
fn reconnection_follows_the_settings() {
    let mut request = request();
    assert_eq!(reconnects(&request), Some(20));
    request.document.set("autoreconnect max retries", Value::Int(5));
    assert_eq!(reconnects(&request), Some(5));
    request.settings.reconnect = false;
    assert_eq!(reconnects(&request), None);
}

#[test]
fn guarded_modes_reach_the_library() {
    let mut request = request();
    request.remote_guard = true;
    assert_eq!(built(&request).remote_guard_mode(), RemoteGuardMode::Negotiate);
    assert_eq!(reconnects(&request), None);
    request.remote_guard = false;
    request.restricted_admin = true;
    request.admin = true;
    let config = built(&request);
    assert!(config.restricted_admin() && config.administrative_session());
}

#[test]
fn udp_is_offered_only_when_asked_and_without_a_gateway() {
    let mut request = request();
    assert!(built(&request).udp_transport_enabled());
    request.udp = false;
    assert!(!built(&request).udp_transport_enabled());
    request.udp = true;
    request.settings.gateway = Gateway {
        usage: GatewayUsage::Use { bypass_local: false },
        host: "gw.example".into(),
        logon: GatewayLogon::AskPassword,
        share_credentials: true,
    };
    assert!(!built(&request).udp_transport_enabled());
}

#[test]
fn only_old_leftovers_of_the_picture_cache_go() {
    let folder = tempfile::tempdir().unwrap();
    let cache = folder.path().join("bitmap-cache.bin");
    let (left_over, other) = (
        folder.path().join("bitmap-cache.bin.12-0.tmp"),
        folder.path().join("other.tmp"),
    );
    for file in [&cache, &left_over, &other] {
        std::fs::write(file, "x").unwrap();
    }
    super::clean_beside(&cache, Duration::from_secs(60));
    assert!(left_over.exists(), "another session may be writing it");
    super::clean_beside(&cache, Duration::ZERO);
    assert!(!left_over.exists() && cache.exists() && other.exists());
}

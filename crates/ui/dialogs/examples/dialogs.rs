//! One dialog with fictional data, above a window that owns it: `dialogs <name> [en]`. The answer goes to the title of
//! the owner. Names: sign_in, retry, certificate, audio, resources, gateway, unknown, unreachable, refused, untrusted,
//! gateway_failure, ended, protocol, message, confirm, progress, usage, server, server_ssh, server_key, host_key,
//! changed_key, ask. `alone`: without owner.

// No console window beside the one to look at.
#![windows_subsystem = "windows"]

use std::fmt::Debug;

use dialogs::*;
use engine::{CertificateInfo, Failure, FailureKind};
use gpui_kit::*;
use rdpfile::{
    AudioCapture, AudioPlayback, AudioQuality, Document, Drives, Gateway, GatewayLogon, GatewayUsage, Logo, Protocol,
    Server, SshSignIn,
};
use ui_kit::{
    i18n::{Language, tr},
    theme,
};

const HOST: &str = "srv-demo.example";

struct Owner {
    _progress: Option<Progress>,
}

impl Render for Owner {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().bg(theme::face())
    }
}

/// Shows the answer in the owner's title. No type here prints a password.
fn done<T: Debug + 'static>(owner: AnyWindowHandle) -> Done<T> {
    Box::new(move |answer, cx| {
        _ = owner.update(cx, |_, window, _| window.set_window_title(&format!("{answer:?}")));
    })
}

fn terminal(sign_in: SshSignIn) -> Server {
    let document = Document::parse("full address:s:srv-web.example:22\r\nusername:s:alice\r\n").unwrap();
    Server {
        name: "Website".into(),
        color: 4,
        logo: Logo::Drawn("terminal".into()),
        tags: vec!["Prod".into()],
        protocol: Protocol::Ssh(sign_in),
        ..Server::new(document)
    }
}

fn open(name: &str, hwnd: isize, owner: AnyWindowHandle, cx: &mut App) -> Option<Progress> {
    let failed = |kind| Failure {
        kind,
        detail: "[connect] custom error, caused by: No connection could be made because the target machine actively \
                 refused it. (os error 10061)"
            .into(),
    };
    let kind = match name {
        "unknown" => Some(FailureKind::Unknown),
        "unreachable" => Some(FailureKind::Unreachable),
        "refused" => Some(FailureKind::SignIn),
        "untrusted" => Some(FailureKind::Certificate),
        "gateway_failure" => Some(FailureKind::Gateway),
        "ended" => Some(FailureKind::ServerEnded),
        "protocol" => Some(FailureKind::Protocol),
        _ => None,
    };
    if let Some(kind) = kind {
        failure(hwnd, HOST, &failed(kind), done(owner), cx);
        return None;
    }
    match name {
        "sign_in" => sign_in(hwnd, HOST, "", false, done(owner), cx),
        "retry" => sign_in(hwnd, HOST, "DEMO\\alice", true, done(owner), cx),
        "certificate" => {
            let info = CertificateInfo {
                host: HOST.into(),
                subject: HOST.into(),
                issuer: "Demo Self-Signed".into(),
                fingerprint: "0123456789ABCDEF".repeat(4),
                reason: "invalid peer certificate: UnknownIssuer".into(),
                gateway: false,
            };
            certificate(hwnd, info, done(owner), cx);
        }
        "audio" => {
            let current = AudioChoice {
                playback: AudioPlayback::ThisComputer,
                capture: AudioCapture::Never,
                quality: AudioQuality::Dynamic,
            };
            audio(hwnd, current, done(owner), cx);
        }
        "resources" => {
            let current = ResourceChoice {
                smart_cards: true,
                webauthn: true,
                ports: false,
                drives: Drives {
                    letters: vec!['D'],
                    ..Drives::default()
                },
            };
            let present = [('C', "Windows"), ('D', "Data & Photos"), ('E', "")]
                .map(|(letter, label)| (letter, label.to_owned()))
                .to_vec();
            resources(hwnd, current, present, done(owner), cx);
        }
        "gateway" => {
            let current = Gateway {
                usage: GatewayUsage::Use { bypass_local: true },
                host: "gw-demo.example".into(),
                logon: GatewayLogon::AskPassword,
                share_credentials: true,
            };
            gateway(hwnd, current, done(owner), cx);
        }
        "confirm" => {
            let text = tr(
                "Votre session des services Bureau à distance va être déconnectée. Continuer ?",
                "Your Remote Desktop Services session will be disconnected. Continue?",
            );
            confirm(hwnd, tr("Déconnexion", "Disconnect"), text, done(owner), cx);
        }
        "progress" => return Some(progress(hwnd, HOST, Box::new(|cx| cx.quit()), cx)),
        "usage" => usage(hwnd, cx),
        "server" => server(
            hwnd,
            Server::new(Document::default()),
            None,
            Some(false),
            done(owner),
            cx,
        ),
        "server_ssh" => server(hwnd, terminal(SshSignIn::Password), None, Some(true), done(owner), cx),
        "server_key" => {
            let key = SshSignIn::Key("C:\\Keys\\web.example".into());
            server(hwnd, terminal(key), None, Some(false), done(owner), cx);
        }
        "host_key" | "changed_key" => {
            let asked = HostKeyQuestion {
                host: "srv-web.example".into(),
                algorithm: "ssh-ed25519".into(),
                fingerprint: format!("SHA256:{}", "Demo0123".repeat(5)),
                known: (name == "changed_key").then(|| format!("SHA256:{}", "Known456".repeat(5))),
            };
            host_key(hwnd, asked, done(owner), cx);
        }
        "ask" => {
            let asked = Asked {
                heading: "srv-web.example".into(),
                text: "Verification code".into(),
                fields: vec![AskedField {
                    caption: "Code:".into(),
                    required: true,
                    ..AskedField::default()
                }],
                remember: None,
                remark: SharedString::default(),
            };
            // The answers are secrets: they cannot be shown.
            ask(hwnd, "SSH", asked, Box::new(|_, _| {}), cx);
        }
        "format" => format(
            hwnd,
            vec![Format::Every(2), Format::Rusty, Format::Windows],
            done(owner),
            cx,
        ),
        _ => message(
            hwnd,
            "RUSTY-RDC",
            tr(
                "Un message court, sans donnée réelle.",
                "A short message, without real data.",
            ),
            done(owner),
            cx,
        ),
    }
    None
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|argument| argument == name);
    // `en`, `de`... after the name of the window.
    let language = arguments.iter().skip(1).find_map(|code| Language::from_code(code));
    ui_kit::i18n::choose(language.or(Some(Language::French)));
    let alone = has("alone");
    let name = arguments.first().cloned().unwrap_or_default();

    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(700.), px(560.)), cx)),
            titlebar: Some(TitlebarOptions {
                title: Some("owner".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        cx.open_window(options, move |window, cx| {
            let hwnd = if alone { 0 } else { win::window::hwnd(window) };
            let progress = open(&name, hwnd, window.window_handle(), cx);
            cx.new(|_| Owner { _progress: progress })
        })
        .detach_and_log_err(cx);
    });
}

//! Messages of the program itself.

use engine::RequestError;
use rdpfile::{Authentication, GatewayUsage, Group, Settings};
use ui_kit::i18n::tr;
use win::monitors::Monitor;

use crate::arguments::BadArgument;

pub fn title() -> &'static str {
    tr("Connexion Bureau à distance", "Remote Desktop Connection")
}

pub fn session_title(name: &str) -> String {
    format!("{name} - {}", title())
}

pub fn terminal_title(name: &str) -> String {
    format!("{name} - SSH")
}

pub fn demo() -> &'static str {
    tr(
        "Ceci est une démonstration : rien n’est enregistré et aucune connexion n’est établie.",
        "This is a demonstration: nothing is saved and no connection is made.",
    )
}

pub fn bad_argument(problem: &BadArgument) -> String {
    let (text, argument) = match problem {
        BadArgument::Unknown(argument) => (
            tr(
                "Option non reconnue ou incomplète : {}",
                "Unknown or incomplete option: {}",
            ),
            argument,
        ),
        BadArgument::Unsupported(argument) => (
            tr(
                "RUSTY-RDC ne prend pas en charge cette option : {}",
                "RUSTY-RDC does not support this option: {}",
            ),
            argument,
        ),
    };
    let help = tr(
        "Lancez « rusty-rdc /? » pour voir toutes les options.",
        "Run “rusty-rdc /?” to see every option.",
    );
    format!("{}\n\n{help}", text.replace("{}", argument))
}

pub fn request_error(error: &RequestError) -> String {
    match error {
        RequestError::NoAddress => tr(
            "Le nom de l’ordinateur est vide. Entrez le nom d’un ordinateur distant.",
            "The computer name field is blank. Enter the name of a remote computer.",
        )
        .into(),
        RequestError::BadAddress => tr(
            "Le nom de l’ordinateur n’est pas valide. Exemples : serveur, serveur.exemple.com:3390, 192.0.2.10.",
            "The computer name is not valid. Examples: server, server.example.com:3390, 192.0.2.10.",
        )
        .into(),
        RequestError::WebAccountUnavailable => tr(
            "RUSTY-RDC ne sait pas encore se connecter avec un compte web. Décochez cette option dans l’onglet Avancé.",
            "RUSTY-RDC cannot sign in with a web account yet. Clear this option in the Advanced tab.",
        )
        .into(),
        RequestError::Unsupported(what) => tr(
            "RUSTY-RDC ne prend pas en charge ce réglage : {}",
            "RUSTY-RDC does not support this setting: {}",
        )
        .replace("{}", what),
        RequestError::Other(error) => tr(
            "La connexion n’a pas pu démarrer : {}",
            "The connection could not start: {}",
        )
        .replace("{}", &error.to_string()),
    }
}

pub fn error(french: &'static str, english: &'static str, error: &dyn std::fmt::Display) -> String {
    format!("{}\n\n{error}", tr(french, english))
}

/// Before connecting with a file somebody else may have written.
pub fn unknown_file(settings: &Settings) -> String {
    let mut lines =
        vec![
        tr(
            "L’auteur de ce fichier de connexion est inconnu. Connectez-vous seulement si vous savez d’où il vient.",
            "The author of this connection file is unknown. Connect only if you know where it comes from.",
        )
        .to_owned(),
        String::new(),
        format!("{} {}", tr("Ordinateur distant :", "Remote computer:"), settings.address),
    ];
    if matches!(settings.gateway.usage, GatewayUsage::Use { .. }) {
        lines.push(format!("{} {}", tr("Passerelle :", "Gateway:"), settings.gateway.host));
    }
    let shared = shared_resources(settings);
    if !shared.is_empty() {
        let label = tr("Accès demandé à cet ordinateur :", "Access requested to this computer:");
        lines.push(format!("{label} {}", shared.join(", ")));
    }
    if settings.authentication == Authentication::ConnectWithoutWarning {
        lines.push(String::new());
        lines.push(
            tr(
                "Attention : ce fichier désactive l’avertissement quand l’identité de l’ordinateur distant ne peut \
                 pas être vérifiée.",
                "Warning: this file turns off the warning shown when the identity of the remote computer cannot be \
                 verified.",
            )
            .into(),
        );
    }
    lines.push(String::new());
    lines.push(tr("Voulez-vous vous connecter ?", "Do you want to connect?").into());
    lines.join("\n")
}

/// The same for several computers at once: all of them, and the most any of them asks for.
pub fn import_error(error: &rdpfile::ImportError) -> String {
    use rdpfile::ImportError as E;
    match error {
        E::Unknown => tr(
            "ce n’est pas une liste de serveurs connue.",
            "this is not a list of servers we know.",
        )
        .into(),
        E::Encrypted => tr(
            "le fichier entier est chiffré. Enregistrez-le à nouveau dans mRemoteNG sans le chiffrement complet.",
            "the whole file is encrypted. Save it again in mRemoteNG without full file encryption.",
        )
        .into(),
        E::TooMany => tr("il contient trop d’ordinateurs.", "it holds too many computers.").into(),
        E::TooLarge => tr("il est trop grand.", "it is too large.").into(),
        E::Xml(line) => {
            tr("il est abîmé vers la ligne {}.", "it is damaged near line {}.").replace("{}", &line.to_string())
        }
        E::File(error) => error.to_string(),
    }
}

pub fn unknown_group(group: &Group) -> String {
    let settings: Vec<_> = group
        .members
        .iter()
        .map(|member| {
            let settings = Settings::from_document(&member.server.document);
            if member.server.protocol.is_ssh() {
                // The rest has no effect there, whatever the file says.
                Settings {
                    address: settings.address,
                    ..not_shared()
                }
            } else {
                settings
            }
        })
        .collect();
    let mut lines = vec![
        tr(
            "L’auteur de ce fichier de connexion est inconnu. Connectez-vous seulement si vous savez d’où il vient.",
            "The author of this connection file is unknown. Connect only if you know where it comes from.",
        )
        .to_owned(),
        String::new(),
        tr("Ordinateurs distants :", "Remote computers:").to_owned(),
    ];
    let mut shared: Vec<&str> = Vec::new();
    for ((member, settings), starts) in group.members.iter().zip(&settings).zip(group.starting()) {
        let mut line = settings.address.clone();
        if !member.server.name.is_empty() {
            line = format!("{line} ({})", member.server.name);
        }
        if member.server.protocol.is_ssh() {
            line = format!("{line}, SSH");
        }
        if matches!(settings.gateway.usage, GatewayUsage::Use { .. }) {
            line = format!("{line}, {} {}", tr("passerelle", "gateway"), settings.gateway.host);
        }
        if !starts {
            line = format!(
                "{line}, {}",
                tr("après un clic dans le dock", "after a click in the dock")
            );
        }
        lines.push(format!("- {line}"));
        for resource in shared_resources(settings) {
            if !shared.contains(&resource) {
                shared.push(resource);
            }
        }
    }
    lines.push(String::new());
    if !shared.is_empty() {
        let label = tr("Accès demandé à cet ordinateur :", "Access requested to this computer:");
        lines.push(format!("{label} {}", shared.join(", ")));
        lines.push(String::new());
    }
    let unchecked = |settings: &Settings| settings.authentication == Authentication::ConnectWithoutWarning;
    if settings.iter().any(unchecked) {
        lines.push(
            tr(
                "Attention : ce fichier désactive l’avertissement quand l’identité d’un ordinateur distant ne peut \
                 pas être vérifiée.",
                "Warning: this file turns off the warning shown when the identity of a remote computer cannot be \
                 verified.",
            )
            .into(),
        );
        lines.push(String::new());
    }
    lines.push(
        tr(
            "Voulez-vous vous connecter à tous ?",
            "Do you want to connect to all of them?",
        )
        .into(),
    );
    lines.join("\n")
}

/// Settings that give nothing of this computer.
fn not_shared() -> Settings {
    Settings {
        clipboard: false,
        printers: false,
        smart_cards: false,
        webauthn: false,
        ports: false,
        drives: rdpfile::Drives::default(),
        audio_capture: rdpfile::AudioCapture::Never,
        ..Settings::default()
    }
}

fn shared_resources(settings: &Settings) -> Vec<&'static str> {
    let drives = &settings.drives;
    [
        (
            drives.all
                || if cfg!(windows) {
                    drives.dynamic || !drives.letters.is_empty()
                } else {
                    drives.letters.contains(&'~')
                },
            if cfg!(windows) {
                tr("lecteurs", "drives")
            } else {
                tr("dossier personnel", "home folder")
            },
        ),
        (settings.clipboard, tr("presse-papiers", "clipboard")),
        (settings.printers, tr("imprimantes", "printers")),
        (
            cfg!(windows) && settings.smart_cards,
            tr("cartes à puce", "smart cards"),
        ),
        (cfg!(windows) && settings.ports, tr("ports série", "serial ports")),
        (
            settings.audio_capture == rdpfile::AudioCapture::ThisComputer,
            tr("microphone", "microphone"),
        ),
        (
            cfg!(windows) && settings.webauthn,
            tr("clés de sécurité", "security keys"),
        ),
    ]
    .into_iter()
    .filter_map(|(on, name)| on.then_some(name))
    .collect()
}

pub fn monitors(monitors: &[Monitor]) -> String {
    let mut lines = vec![tr("Moniteurs de cet ordinateur :", "Monitors of this computer:").to_owned()];
    lines.extend(monitors.iter().enumerate().map(|(index, monitor)| {
        let primary = if monitor.primary {
            tr(", principal", ", primary")
        } else {
            ""
        };
        let Monitor {
            left,
            top,
            width,
            height,
            ..
        } = monitor;
        format!("{index} : {width} x {height} ({left}, {top}{primary})")
    }));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use rdpfile::Drives;

    use super::*;

    #[test]
    fn a_file_shows_what_it_asks_for() {
        ui_kit::i18n::set_french(false);
        let mut settings = Settings {
            address: "srv.example".into(),
            ..Settings::default()
        };
        settings.drives = Drives {
            all: true,
            ..Drives::default()
        };
        settings.authentication = Authentication::ConnectWithoutWarning;
        let text = unknown_file(&settings);
        let shared = if cfg!(windows) {
            "drives, clipboard"
        } else {
            "home folder, clipboard"
        };
        for part in ["srv.example", shared, "turns off the warning"] {
            assert!(text.contains(part), "{part} is missing from {text}");
        }
        settings.authentication = Authentication::Warn;
        assert!(!unknown_file(&settings).contains("turns off"));
    }
}

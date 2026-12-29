//! `--demo`: made-up data, and nothing of this computer or its user.

use std::path::PathBuf;

use dock::Item;
use launcher::{Card, Environment};
use rdpfile::{Document, Group, Logo, Member, Protocol, Server, Settings, SshSignIn};
use ui_kit::i18n::tr;

use crate::sessions::face;

pub fn document() -> Document {
    let mut document = Document::default();
    Settings {
        address: "srv-demo.example".into(),
        username: "DEMO\\alice".into(),
        ..Settings::default()
    }
    .apply_to(&mut document);
    document
}

pub fn environment() -> Environment {
    Environment {
        recent: ["srv-demo.example", "poste-12.example", "192.0.2.10"]
            .map(Into::into)
            .to_vec(),
        has_saved_sign_in: true,
        sizes: vec![
            (640, 480),
            (800, 600),
            (1024, 768),
            (1280, 720),
            (1600, 900),
            (1920, 1080),
        ],
    }
}

/// Some of the cards, connected but for the last one.
pub fn sessions(cards: &[Card]) -> Vec<Item> {
    (1..)
        .zip(cards.iter().take(5))
        .map(|(id, card)| Item {
            id,
            name: card.server.title().to_owned().into(),
            address: card.server.shown_address().to_owned().into(),
            face: face(card),
            open: id != 5,
            connected: id != 3 && id != 5,
            ssh: card.server.protocol.is_ssh(),
            split: Some(false),
        })
        .collect()
}

/// Never read nor written.
pub fn file() -> (Group, PathBuf) {
    let mut members = cards();
    // The first one starts with the file.
    let members = members.drain(3..6).enumerate().map(|(index, card)| Member {
        server: Server {
            waits: index > 0,
            ..card.server
        },
        picture: None,
    });
    let name = tr("Magasins", "Shops");
    let group = Group {
        name: name.into(),
        members: members.collect(),
    };
    (group, format!("{name}.rrdp").into())
}

/// As from a file of another program.
pub fn import() -> crate::import::Found {
    let servers = cards().into_iter().map(|card| card.server);
    let mut servers: Vec<_> = servers.filter(|server| !server.protocol.is_ssh()).collect();
    for (index, server) in servers.iter_mut().enumerate().skip(3) {
        server
            .document
            .set("full address", rdpfile::Value::Str(format!("192.0.2.{}", 100 + index)));
    }
    crate::import::Found {
        import: rdpfile::Import { servers, skipped: 4 },
        unread: Vec::new(),
    }
}

pub fn cards() -> Vec<Card> {
    [
        (
            "1",
            tr("Comptabilité", "Accounting"),
            "srv-compta.example",
            0,
            "building-2",
        ),
        ("2", tr("Base de données", "Database"), "srv-sql.example", 5, "database"),
        ("3", tr("Fichiers", "Files"), "srv-files.example", 7, "hard-drive"),
        ("8", tr("Site web", "Web site"), "srv-web.example:22", 1, "terminal"),
        (
            "4",
            tr("Poste de l’accueil", "Front desk"),
            "poste-12.example",
            3,
            "monitor",
        ),
        ("5", tr("Boutique", "Shop"), "192.0.2.10", 2, "store"),
        ("6", tr("Entrepôt", "Warehouse"), "192.0.2.24", 8, "warehouse"),
        (
            "9",
            tr("Supervision", "Monitoring"),
            "srv-mon.example:2222",
            4,
            "terminal",
        ),
        ("7", "", "srv-demo.example", 9, "server"),
    ]
    .map(|(id, name, address, color, logo)| {
        let mut document = Document::default();
        Settings {
            address: address.into(),
            username: if logo == "terminal" { "alice" } else { "DEMO\\alice" }.into(),
            ..Settings::default()
        }
        .apply_to(&mut document);
        Card {
            server: Server {
                id: id.into(),
                name: name.into(),
                color,
                logo: Logo::Drawn(logo.into()),
                tags: match id {
                    "1" | "2" => vec![tr("Siège", "Head office").into(), "Prod".into()],
                    "3" => vec![tr("Siège", "Head office").into()],
                    "5" | "6" => vec![tr("Magasins", "Shops").into()],
                    _ => Vec::new(),
                },
                note: if id == "2" {
                    tr("Sauvegarde à 22\u{a0}h", "Backup at 10 pm").into()
                } else {
                    String::new()
                },
                favorite: id == "2",
                waits: false,
                protocol: match id {
                    "8" => Protocol::Ssh(SshSignIn::Password),
                    "9" => Protocol::Ssh(SshSignIn::Agent),
                    _ => Protocol::Rdp,
                },
                document,
            },
            picture: None,
        }
    })
    .to_vec()
}

/// What a terminal shows after a few commands.
pub fn terminal() -> String {
    let prompt = "\x1b[1;32malice@srv-web\x1b[0m:\x1b[1;34m~\x1b[0m$ ";
    let lines = [
        "Debian GNU/Linux 13".to_owned(),
        String::new(),
        format!("{prompt}systemctl status nginx"),
        "\x1b[1;32m●\x1b[0m nginx.service - A high performance web server".into(),
        "     Loaded: loaded (/usr/lib/systemd/system/nginx.service; \x1b[1;32menabled\x1b[0m)".into(),
        "     Active: \x1b[1;32mactive (running)\x1b[0m since Mon 08:14:02 CET; 3 days ago".into(),
        "   Main PID: 812 (nginx)".into(),
        "      Tasks: 5 (limit: 9254)".into(),
        "     Memory: 11.2M".into(),
        String::new(),
        format!("{prompt}df -h /"),
        "Filesystem      Size  Used Avail Use% Mounted on".into(),
        "/dev/sda1        49G   18G   29G  39% /".into(),
        String::new(),
        format!("{prompt}tail -n 4 /var/log/nginx/access.log"),
        "192.0.2.24 \"GET / HTTP/2\" \x1b[32m200\x1b[0m 5120".into(),
        "192.0.2.24 \"GET /style.css HTTP/2\" \x1b[32m200\x1b[0m 1874".into(),
        "192.0.2.31 \"GET /old-page HTTP/2\" \x1b[33m404\x1b[0m 162".into(),
        "192.0.2.10 \"POST /contact HTTP/2\" \x1b[31m500\x1b[0m 98".into(),
        String::new(),
        prompt.to_owned(),
    ];
    lines.join("\r\n")
}

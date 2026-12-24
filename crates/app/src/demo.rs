//! `--demo`: made-up data, and nothing of this computer or its user.

use std::path::PathBuf;

use dock::Item;
use launcher::{Card, Environment};
use rdpfile::{Document, Group, Logo, Member, Server, Settings};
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
            address: card.server.address().to_owned().into(),
            face: face(card),
            open: id != 5,
            connected: id != 3 && id != 5,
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
    let mut servers: Vec<_> = cards().into_iter().map(|card| card.server).collect();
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
        (
            "4",
            tr("Poste de l’accueil", "Front desk"),
            "poste-12.example",
            3,
            "monitor",
        ),
        ("5", tr("Boutique", "Shop"), "192.0.2.10", 2, "store"),
        ("6", tr("Entrepôt", "Warehouse"), "192.0.2.24", 8, "warehouse"),
        ("7", "", "srv-demo.example", 9, "server"),
    ]
    .map(|(id, name, address, color, logo)| {
        let mut document = Document::default();
        Settings {
            address: address.into(),
            username: "DEMO\\alice".into(),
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
                document,
            },
            picture: None,
        }
    })
    .to_vec()
}

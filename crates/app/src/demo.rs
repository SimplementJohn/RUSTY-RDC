//! `--demo`: made-up data, and nothing of this computer or its user.

use launcher::Environment;
use rdpfile::{Document, Settings};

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

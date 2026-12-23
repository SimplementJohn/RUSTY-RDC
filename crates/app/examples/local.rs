//! The whole program against the test server of this computer, with settings in a temporary folder. Sign in as `demo`
//! with the password of `test_server::PASSWORD`. For checks by hand and by script, without any real host.

use rdpfile::{DisplaySize, Document, Settings, Store};
use test_server::{TestServer, USERNAME};

fn main() -> anyhow::Result<()> {
    let server = TestServer::start(1024, 768, 10)?;
    let folder = tempfile::tempdir()?;
    let store = Store::new(folder.path().into(), None);
    store.set_preference("automatic-updates", "off")?;
    let mut document = Document::default();
    Settings {
        address: server.address().to_string(),
        username: USERNAME.into(),
        display: DisplaySize::Fixed {
            width: 1024,
            height: 768,
        },
        clipboard: false,
        printers: false,
        smart_cards: false,
        webauthn: false,
        ..Settings::default()
    }
    .apply_to(&mut document);
    store.save(&document)?;
    app::run(app::Arguments::parse(std::env::args().skip(1)), Some(store));
    println!("ended normally; the server saw {} inputs", server.seen().len());
    Ok(())
}

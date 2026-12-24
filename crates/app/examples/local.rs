//! The whole program against the test server of this computer, with settings in a temporary folder. Sign in as `demo`
//! with the password of `test_server::PASSWORD`. For checks by hand and by script, without any real host.
//! With `LOCAL_SERVERS=3` in the environment, three saved servers are there, each with a server of its own, and
//! `LOCAL_FULL=1` opens them in full screen.

use rdpfile::{DisplaySize, Document, Server, Settings, Store};
use test_server::{TestServer, USERNAME};

fn main() -> anyhow::Result<()> {
    let server = TestServer::start(1024, 768, 10)?;
    let folder = tempfile::tempdir()?;
    let store = Store::new(folder.path().into(), None);
    store.set_preference("automatic-updates", "off")?;
    let settings = Settings {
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
    };
    let mut document = Document::default();
    settings.apply_to(&mut document);
    store.save(&document)?;
    let count = std::env::var("LOCAL_SERVERS").map_or(Ok(0), |count| count.parse())?;
    let full = std::env::var("LOCAL_FULL").is_ok();
    let mut servers = Vec::new();
    for index in 1..=count {
        let server = TestServer::start(1024, 768, 10)?;
        let settings = Settings {
            address: server.address().to_string(),
            display: if full {
                DisplaySize::FullScreen
            } else {
                settings.display
            },
            ..settings.clone()
        };
        let mut document = Document::default();
        settings.apply_to(&mut document);
        store.save_server(&Server {
            name: format!("Test {index}"),
            color: index,
            ..Server::new(document)
        })?;
        servers.push(server);
    }
    app::run(app::Arguments::parse(std::env::args().skip(1)), Some(store));
    println!("ended normally; the server saw {} inputs", server.seen().len());
    Ok(())
}

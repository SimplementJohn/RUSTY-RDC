//! The program: it opens the windows and connects the launcher, the dialogs, the engine and the session.

mod add_on;
mod arguments;
mod client;
mod connection;
mod demo;
mod desktop;
mod groups;
mod handle;
mod hover;
mod import;
mod install;
mod log_file;
mod opened;
mod remote;
mod servers;
mod sessions;
mod shared;
mod shell;
mod side;
mod terminals;
mod texts;
mod updates;
mod watchdog;

use gpui_kit::*;
use rdpfile::Store;
use tokio::sync::mpsc;
use ui_kit::{host, i18n, theme};
use win::single_instance::{self, Start};

pub use arguments::{Arguments, BadArgument};
use client::Client;
use sessions::Starts;
pub use updates::version;

/// Of the window that takes the later starts.
const PROGRAM: &str = "RustyRDC.SingleInstance";

/// The program of the user. When it runs already, this start only tells it what to do.
pub fn start(line: Vec<String>) {
    let mut line = line;
    let mut dark = None;
    if add_on::is_running() {
        let read = add_on::Line::read(line);
        read.apply();
        dark = read.is_dark();
        line = read.arguments;
    }
    let mut arguments = Arguments::parse(line.iter().cloned());
    if let Ok(arguments) = &mut arguments {
        // Rusty Files asks for this before it removes the folder. As an add-on we change nothing outside of it, and the
        // question of an installed RUSTY-RDC would be about that one.
        if add_on::is_running() && arguments.uninstall {
            return;
        }
        // Without the file of the look, or before it.
        arguments.dark_at_first = dark;
    }
    let mut starts = None;
    if arguments.as_ref().is_ok_and(|arguments| !arguments.stands_alone()) {
        let folder = std::env::current_dir().unwrap_or_default();
        let line: Vec<String> = [folder.to_string_lossy().into_owned()]
            .into_iter()
            .chain(line)
            .collect();
        let (sender, lines) = mpsc::unbounded_channel();
        match single_instance::start(PROGRAM, &line, move |line| _ = sender.send(line)) {
            Start::Sent => return,
            Start::Alone(receiver) => starts = receiver.map(|receiver| Starts { receiver, lines }),
        }
    }
    run_with(arguments, Store::for_user().ok(), starts);
}

/// Runs until the last window closes, whatever else runs. `store`: what we remember; `None` when the user's folder cannot
/// be found.
pub fn run(arguments: Result<Arguments, BadArgument>, store: Option<Store>) {
    run_with(arguments, store, None);
}

fn run_with(arguments: Result<Arguments, BadArgument>, store: Option<Store>, starts: Option<Starts>) {
    let (arguments, problem) = match arguments {
        Ok(arguments) => (arguments, None),
        Err(problem) => (Arguments::default(), Some(problem)),
    };
    add_on::start(None);
    theme::force_dark(
        arguments
            .dark
            .or(arguments.dark_at_first.filter(|_| !host::is_present())),
    );
    // Made-up data must stay free of the user's own.
    let store = store.filter(|_| arguments.demo.is_none());
    if let Some(store) = &store {
        log_file::start(store.folder());
        theme::set_appearance(updates::saved_appearance(store));
        add_on::start(Some(store));
    }
    let saved = store.as_ref().and_then(updates::saved_language);
    i18n::choose(arguments.language.or(saved));
    if arguments.style.is_some() || arguments.material.is_some() {
        host::follow(false);
        let look = theme::appearance();
        theme::set_appearance(theme::Appearance {
            style: arguments.style.unwrap_or(look.style),
            material: arguments.material.unwrap_or(look.material),
            ..look
        });
    }

    log::info!(
        "RUSTY-RDC {} starts on {}, {:?}",
        updates::version_and_architecture(),
        win::process::system(),
        theme::appearance()
    );

    let application = gpui_kit::application().with_quit_mode(QuitMode::Explicit);
    application.run(move |cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        watchdog::start(cx);
        #[cfg(target_os = "linux")]
        {
            engine::set_keyboard_layout(win::keyboard::layout());
            cx.spawn(async |_| win::events::run().await).detach();
        }
        Client::start(arguments, problem, store, starts, cx);
    });
    // Without this line in the log, the program did not end by itself.
    log::info!("RUSTY-RDC ends");
}

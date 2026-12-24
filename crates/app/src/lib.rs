//! The program: it opens the windows and connects the launcher, the dialogs, the engine and the session.

mod arguments;
mod client;
mod demo;
mod desktop;
mod log_file;
mod texts;
mod updates;
mod watchdog;

use gpui_kit::*;
use rdpfile::Store;
use ui_kit::{i18n, theme};

pub use arguments::{Arguments, BadArgument};
use client::Client;

/// Runs until the last window closes. `store`: what we remember; `None` when the user's folder cannot be found.
pub fn run(arguments: Result<Arguments, BadArgument>, store: Option<Store>) {
    let (arguments, problem) = match arguments {
        Ok(arguments) => (arguments, None),
        Err(problem) => (Arguments::default(), Some(problem)),
    };
    if let Some(french) = arguments.french {
        i18n::set_french(french);
    }
    theme::force_dark(arguments.dark);
    // Made-up data must stay free of the user's own.
    let store = store.filter(|_| arguments.demo.is_none());
    if let Some(store) = &store {
        log_file::start(store.folder());
        theme::set_appearance(updates::saved_appearance(store));
    }
    if let Some(modern) = arguments.modern {
        theme::set_appearance(theme::Appearance {
            style: if modern {
                theme::Style::Modern
            } else {
                theme::Style::Classic
            },
            ..theme::appearance()
        });
    }

    log::info!(
        "RUSTY-RDC {} starts on Windows {}, {:?}",
        updates::version_and_architecture(),
        win::process::windows_version(),
        theme::appearance()
    );

    let application = gpui_kit::application().with_quit_mode(QuitMode::Explicit);
    application.run(move |cx| {
        gpui_kit::init(cx);
        theme::init(cx);
        watchdog::start(cx);
        Client::start(arguments, problem, store, cx);
    });
}

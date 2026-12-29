//! Saved servers from the files of other programs.

use std::path::{Path, PathBuf};

use dialogs::ImportEntry;
use gpui_kit::{Context, SharedString};
use launcher::Tab;
use rdpfile::{Group, Import, Server, Settings};
use ui_kit::i18n::tr;

use crate::{
    client::{Client, answer},
    groups::same_server,
    texts,
};

/// What the chosen files hold together.
#[derive(Default)]
pub(crate) struct Found {
    pub import: Import,
    /// Name of each file that cannot be used, and why.
    pub unread: Vec<String>,
}

fn read(path: &Path) -> Result<Import, String> {
    let size = std::fs::metadata(path).map_err(|error| error.to_string())?.len();
    // A wrong file must not fill the memory.
    if size > Group::MAX_BYTES {
        return Err(tr("Le fichier est trop grand.", "The file is too large.").into());
    }
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let name = path.file_stem().unwrap_or_default().to_string_lossy();
    rdpfile::import(&bytes, &name).map_err(|error| texts::import_error(&error))
}

fn read_all(paths: &[PathBuf]) -> Found {
    let mut found = Found::default();
    for path in paths {
        match read(path) {
            Ok(import) => {
                found.import.servers.extend(import.servers);
                found.import.skipped += import.skipped;
            }
            Err(error) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                found.unread.push(format!("{name}\u{a0}: {error}"));
            }
        }
    }
    found
}

/// The same user on the same computer. Two accounts on one computer are two servers.
fn is_known(server: &Server, known: &Server) -> bool {
    let [a, b] = [server, known].map(|server| Settings::from_document(&server.document));
    same_server(server, known) && a.username.eq_ignore_ascii_case(&b.username)
}

impl Client {
    pub(crate) fn choose_lists(&mut self, cx: &mut Context<Self>) {
        let chosen = win::dialogs::open_lists(self.owner(), tr("Importer des serveurs", "Import servers"));
        let found = cx.background_executor().clone();
        let chosen = async move {
            let paths = chosen.await?;
            // The files may be on a server.
            let read = (!paths.is_empty()).then(|| found.spawn(async move { read_all(&paths) }));
            Ok(match read {
                Some(read) => Some(read.await),
                None => None,
            })
        };
        self.with_chosen_file(chosen, cx, Self::review_import);
    }

    /// Nothing is saved before the user has seen the list.
    pub(crate) fn review_import(&mut self, found: Found, cx: &mut Context<Self>) {
        let Found { import, unread } = found;
        if import.servers.is_empty() {
            let reason = if unread.is_empty() {
                tr("Aucun ordinateur à importer.", "No computer to import.").to_owned()
            } else {
                unread.join("\n")
            };
            return self.tell(
                &texts::error("Rien n’a été importé.", "Nothing was imported.", &reason),
                cx,
            );
        }
        let mut entries: Vec<ImportEntry> = Vec::with_capacity(import.servers.len());
        for server in import.servers {
            let known = self.cards.iter().any(|card| is_known(&server, &card.server))
                || entries.iter().any(|entry| is_known(&server, &entry.server));
            entries.push(ImportEntry {
                server,
                known,
                chosen: !known,
            });
        }
        let mut remarks: Vec<SharedString> = Vec::new();
        if import.skipped > 0 {
            let text = tr(
                "Laissés de côté, car sans adresse ou pour un autre protocole : {}",
                "Left out, without an address or for another protocol: {}",
            );
            remarks.push(text.replace("{}", &import.skipped.to_string()).into());
        }
        remarks.extend(unread.into_iter().map(Into::into));
        let done = answer(cx, |this: &mut Self, chosen: Option<Vec<Server>>, cx| {
            if let Some(servers) = chosen {
                this.add_servers(servers, cx);
            }
        });
        dialogs::import(self.owner(), entries, remarks, done, cx);
    }

    fn add_servers(&mut self, servers: Vec<Server>, cx: &mut Context<Self>) {
        if self.arguments.demo.is_some() {
            return self.tell(texts::demo(), cx);
        }
        let Some(store) = &self.store else {
            return self.tell(tr("Aucun dossier de réglages.", "No settings folder."), cx);
        };
        let saved = store.add_servers(&servers);
        self.succeeded(saved, cx);
        // Some of them may be there even after an error.
        self.reload_servers(cx);
        self.show_tab(Tab::Servers, cx);
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, TestAppContext};
    use rdpfile::Store;

    use super::*;
    use crate::arguments::Arguments;

    #[test]
    fn a_bad_file_hides_no_other() {
        ui_kit::i18n::set_french(false);
        let folder = tempfile::tempdir().unwrap();
        let paths = [
            ("Paie.rdp", "full address:s:srv.example\r\n"),
            ("bad.xml", "<Connections FullFileEncryption='True'/>"),
        ]
        .map(|(name, text)| {
            let path = folder.path().join(name);
            std::fs::write(&path, text).unwrap();
            path
        });
        let found = read_all(&paths);
        assert_eq!(found.import.servers[0].title(), "Paie");
        assert_eq!(found.unread.len(), 1);
        assert!(found.unread[0].starts_with("bad.xml"));
    }

    #[gpui_kit::test]
    fn imported_servers_come_after_the_others(cx: &mut TestAppContext) {
        ui_kit::i18n::set_french(false);
        let folder = tempfile::tempdir().unwrap();
        let store = Store::new(folder.path().into(), None);
        let client = cx.new(|_| Client::new(Arguments::default(), Some(store)));
        let read = |text: &str| rdpfile::import(text.as_bytes(), "").unwrap().servers;
        client.update(cx, |client, cx| {
            client.add_servers(read("full address:s:a.example"), cx);
            client.add_servers(read("full address:s:b.example\r\nusername:s:bob"), cx);
            let addresses: Vec<_> = client.cards.iter().map(|card| card.server.address()).collect();
            assert_eq!(addresses, ["a.example", "b.example"]);
            let again = read("full address:s:B.example\r\nusername:s:Bob").remove(0);
            assert!(is_known(&again, &client.cards[1].server));
            assert!(!is_known(&read("full address:s:b.example")[0], &client.cards[1].server));
        });
    }
}

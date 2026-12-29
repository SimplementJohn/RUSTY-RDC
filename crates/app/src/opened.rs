//! A `.rrdp` file open in the Servers tab, in the place of the saved servers. As with those, each change is saved at
//! once.

use std::path::PathBuf;

use dialogs::{ImportEntry, ServerAnswer};
use gpui_kit::*;
use launcher::{Card, LauncherEvent};
use rdpfile::{Document, Group, Logo, Member, ParseError, Server};
use ui_kit::i18n::tr;

use crate::{
    client::{Client, answer, cannot_save},
    groups::{decoded, is_same},
    texts,
};

pub(crate) struct Opened {
    path: PathBuf,
    group: Group,
}

impl Opened {
    fn cards(&self) -> Vec<Card> {
        let card = |member: &Member| Card {
            server: member.server.clone(),
            picture: decoded(member),
        };
        self.group.members.iter().map(card).collect()
    }

    fn member(&self, id: &str) -> Option<&Member> {
        self.group.members.iter().find(|member| member.server.id == id)
    }
}

/// The same computer under an id of its own.
fn copy(server: &Server) -> Server {
    Server {
        name: server.name.clone(),
        color: server.color,
        logo: server.logo.clone(),
        tags: server.tags.clone(),
        waits: server.waits,
        protocol: server.protocol.clone(),
        ..Server::new(server.document.clone())
    }
}

impl Client {
    /// What the Servers tab shows, and the name of the file it comes from.
    pub(crate) fn shown_servers(&self) -> (Vec<Card>, Option<SharedString>) {
        match &self.opened {
            Some(opened) => {
                let name = opened.path.file_name().unwrap_or_default().to_string_lossy();
                (opened.cards(), Some(name.into_owned().into()))
            }
            None => (self.cards.clone(), None),
        }
    }

    /// The caller shows the launcher.
    pub(crate) fn open_in_servers(&mut self, group: Group, path: PathBuf, cx: &mut Context<Self>) {
        self.leave_server(cx);
        self.opened = Some(Opened { path, group });
        self.show_servers(cx);
    }

    /// Back to the saved servers.
    pub(crate) fn close_file(&mut self, cx: &mut Context<Self>) {
        if self.opened.take().is_some() {
            self.show_servers(cx);
        }
    }

    /// Another dialog wrote this file: the tab goes on with it.
    pub(crate) fn file_written(&mut self, path: PathBuf, group: Group, cx: &mut Context<Self>) {
        if self.opened.is_some() {
            self.opened = Some(Opened { path, group });
            self.show_servers(cx);
        }
    }

    /// What the Servers tab asks for while it shows a file. Returns whether that was it.
    pub(crate) fn file_event(&mut self, event: &LauncherEvent, cx: &mut Context<Self>) -> bool {
        let Some(opened) = &self.opened else { return false };
        match event {
            LauncherEvent::AddServer => self.edit_member(Server::new(Document::default()), cx),
            LauncherEvent::EditServer(id) => {
                if let Some(member) = opened.member(id) {
                    self.edit_member(member.server.clone(), cx);
                }
            }
            LauncherEvent::ConnectServer(id) => {
                let group = Group {
                    name: opened.group.name.clone(),
                    members: opened.member(id).cloned().into_iter().collect(),
                };
                self.connect_file(group, cx);
            }
            LauncherEvent::ConnectFile => {
                let mut group = opened.group.clone();
                // Every one, whatever the file does by itself.
                group.members.iter_mut().for_each(|member| member.server.waits = false);
                self.connect_file(group, cx);
            }
            LauncherEvent::StartServer(id) => self.change_file(cx, |group| {
                let mut members = group.members.iter_mut();
                if let Some(member) = members.find(|member| member.server.id == *id) {
                    member.server.waits = !member.server.waits;
                }
            }),
            LauncherEvent::DuplicateServer(id) => self.change_file(cx, |group| {
                let Some(at) = group.members.iter().position(|member| member.server.id == *id) else {
                    return;
                };
                let member = &group.members[at];
                let mut server = copy(&member.server);
                server.name = tr("{} (copie)", "{} (copy)").replace("{}", member.server.title());
                let picture = member.picture.clone();
                group.members.insert(at + 1, Member { server, picture });
            }),
            LauncherEvent::ExportServer(id) => {
                if let Some(member) = opened.member(id) {
                    self.write_server_file(member.server.clone(), false, cx);
                }
            }
            LauncherEvent::DeleteServer(id) => self.ask_to_remove(id, cx),
            LauncherEvent::OrderServers(ids) => self.change_file(cx, |group| {
                let place = |member: &Member| ids.iter().position(|id| *id == member.server.id);
                group.members.sort_by_key(|member| place(member).unwrap_or(ids.len()));
            }),
            LauncherEvent::AddSavedServers => self.choose_saved(cx),
            LauncherEvent::MakeGroup => {
                let (group, path) = (opened.group.clone(), opened.path.clone());
                self.edit_group(group, path, cx);
            }
            LauncherEvent::CloseFile => self.close_file(cx),
            _ => return false,
        }
        true
    }

    fn connect_file(&mut self, group: Group, cx: &mut Context<Self>) {
        if self.arguments.demo.is_some() {
            return self.tell(texts::demo(), cx);
        }
        // Somebody else may have made it: what it asks for is shown before connecting.
        self.ask_about_group(group, self.flags, cx);
    }

    /// Nothing changes in the tab unless it is in the file.
    fn change_file(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Group)) {
        let Some(opened) = &mut self.opened else { return };
        let mut group = opened.group.clone();
        change(&mut group);
        let written = if self.arguments.demo.is_some() {
            Err(texts::demo().to_owned())
        } else if group.members.len() > Group::MAX_MEMBERS {
            Err(cannot_save(&ParseError::TooMany(Group::MAX_MEMBERS)))
        } else {
            std::fs::write(&opened.path, group.to_bytes()).map_err(|error| cannot_save(&error))
        };
        match written {
            Ok(()) => opened.group = group,
            Err(text) => self.tell(&text, cx),
        }
        self.show_servers(cx);
    }

    /// Whether the answer of a dialog is still about the file it was opened for.
    fn shows(&self, path: Option<&PathBuf>) -> bool {
        path.is_some() && self.opened.as_ref().map(|opened| &opened.path) == path
    }

    fn edit_member(&mut self, server: Server, cx: &mut Context<Self>) {
        let member = self.opened.as_ref().and_then(|opened| opened.member(&server.id));
        let picture = member.and_then(decoded);
        let path = self.opened.as_ref().map(|opened| opened.path.clone());
        let done = answer(cx, move |this: &mut Self, given: Option<ServerAnswer>, cx| {
            let Some(ServerAnswer { server, picture, .. }) = given.filter(|_| this.shows(path.as_ref())) else {
                return;
            };
            this.change_file(cx, |group| {
                let mut members = group.members.iter_mut();
                match members.find(|member| member.server.id == server.id) {
                    Some(member) => {
                        member.server = server;
                        member.picture = picture.or(member.picture.take());
                    }
                    None => group.members.push(Member { server, picture }),
                }
            });
        });
        dialogs::server(self.owner(), server, picture, None, done, cx);
    }

    fn ask_to_remove(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(member) = self.opened.as_ref().and_then(|opened| opened.member(id)) else {
            return;
        };
        let question = tr(
            "Voulez-vous retirer le serveur «\u{a0}{}\u{a0}» de ce fichier ?",
            "Do you want to remove the server “{}” from this file?",
        )
        .replace("{}", member.server.title());
        let id = id.to_owned();
        let done = answer(cx, move |this: &mut Self, yes: Option<()>, cx| {
            if yes.is_some() {
                this.change_file(cx, |group| group.members.retain(|member| member.server.id != id));
            }
        });
        dialogs::confirm(self.owner(), texts::title(), &question, done, cx);
    }

    /// The saved servers that are not in the file yet.
    fn choose_saved(&mut self, cx: &mut Context<Self>) {
        let Some(opened) = &self.opened else { return };
        let is_there = |server: &Server| {
            let mut members = opened.group.members.iter();
            members.any(|member| is_same(&member.server, server))
        };
        let others = self.cards.iter().filter(|card| !is_there(&card.server));
        let entries: Vec<_> = others
            .map(|card| ImportEntry {
                server: card.server.clone(),
                known: false,
                chosen: false,
            })
            .collect();
        if entries.is_empty() {
            let text = tr(
                "Aucun autre serveur enregistré à ajouter à ce fichier.",
                "There is no other saved server to add to this file.",
            );
            return self.tell(text, cx);
        }
        let path = Some(opened.path.clone());
        let done = answer(cx, move |this: &mut Self, chosen: Option<Vec<Server>>, cx| {
            let Some(servers) = chosen.filter(|_| this.shows(path.as_ref())) else {
                return;
            };
            let member = |server: &Server| Member {
                server: copy(server),
                picture: this.picture_file(server),
            };
            let members: Vec<_> = servers.iter().map(member).collect();
            this.change_file(cx, |group| group.members.extend(members));
        });
        dialogs::import(self.owner(), entries, Vec::new(), done, cx);
    }

    /// The PNG file of the logo of a server, saved or of the open file.
    pub(crate) fn picture_file(&self, server: &Server) -> Option<Vec<u8>> {
        if server.logo != Logo::Picture {
            return None;
        }
        match self.opened.as_ref().and_then(|opened| opened.member(&server.id)) {
            Some(member) => member.picture.clone(),
            None => self.store.as_ref()?.server_picture(&server.id),
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext as _, TestAppContext};
    use launcher::LauncherEvent;
    use rdpfile::{Document, Group, Member, Server, Value};

    use crate::{
        arguments::Arguments,
        client::{Client, File, read_file_to_edit},
    };

    fn member(address: &str) -> Member {
        let mut document = Document::default();
        document.set("full address", Value::Str(address.into()));
        Member {
            server: Server::new(document),
            picture: None,
        }
    }

    #[gpui_kit::test]
    fn changes_of_the_servers_of_a_file_are_in_the_file(cx: &mut TestAppContext) {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Paie.rrdp");
        std::fs::write(&path, "full address:s:a.example\r\naudiomode:i:2\r\n").unwrap();
        let read = || {
            let Ok(File::Group(group)) = read_file_to_edit(&path) else {
                panic!("not a group");
            };
            group
        };
        let addresses = |group: &Group| -> Vec<String> {
            let members = group.members.iter();
            members.map(|member| member.server.address().to_owned()).collect()
        };
        let client = cx.new(|_| Client::new(Arguments::default(), None));
        client.update(cx, |client, cx| {
            assert!(!client.file_event(&LauncherEvent::AddServer, cx), "no file");
            client.open_in_servers(read(), path.clone(), cx);
            client.change_file(cx, |group| group.members.push(member("b.example")));
            assert_eq!(addresses(&read()), ["a.example", "b.example"]);

            let (cards, name) = client.shown_servers();
            assert_eq!(name.as_deref(), Some("Paie.rrdp"));
            let ids: Vec<_> = cards.iter().map(|card| card.server.id.clone()).collect();
            let order = LauncherEvent::OrderServers(vec![ids[1].clone(), ids[0].clone()]);
            assert!(client.file_event(&order, cx));
            assert!(client.file_event(&LauncherEvent::DuplicateServer(ids[0].clone()), cx));
            let saved = read();
            assert_eq!(addresses(&saved), ["b.example", "a.example", "a.example"]);
            assert_eq!(saved.members[2].server.document.int("audiomode"), Some(2));

            assert!(client.file_event(&LauncherEvent::StartServer(ids[1].clone()), cx));
            assert_eq!(read().starting(), [false, true, true]);

            assert!(client.cards.is_empty(), "the saved servers are others");
            client.close_file(cx);
            assert!(client.shown_servers().1.is_none());
        });
    }

    #[gpui_kit::test]
    fn what_is_not_saved_is_not_shown(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let folder = tempfile::tempdir().unwrap();
        let client = cx.new(|_| Client::new(Arguments::default(), None));
        client.update(cx, |client, cx| {
            let group = Group {
                name: String::new(),
                members: vec![member("a.example")],
            };
            // A folder: it cannot be written.
            client.open_in_servers(group, folder.path().into(), cx);
            client.change_file(cx, |group| group.members.clear());
            assert_eq!(client.shown_servers().0.len(), 1);
        });
    }
}

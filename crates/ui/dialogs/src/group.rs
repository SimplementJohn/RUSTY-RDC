//! Several computers in one file: which ones, in what order, and how each looks in the dock.

use gpui_kit::{prelude::FluentBuilder, *};
use rdpfile::{Document, Group, Logo, Member, Server, Value};
use ui_kit::{
    i18n::tr,
    theme,
    tile::tile,
    widgets::{TextField, button, checkbox, label, pressable, scroll_list, text},
};

use crate::{
    GroupAnswer, GroupEntry,
    frame::{Closer, handler},
    parts,
    server::{colors, logos, start_box},
};

pub const WIDTH: f32 = 460.;
const ROW: f32 = 32.;
const LIST: f32 = 6. * ROW;

pub struct GroupForm {
    entries: Vec<GroupEntry>,
    selected: usize,
    title: Entity<TextField>,
    /// Of the selected computer.
    name: Entity<TextField>,
    address: Entity<TextField>,
    /// The file the group comes from.
    file: Option<std::path::PathBuf>,
    scroll: ScrollHandle,
    closer: Closer<GroupAnswer>,
}

impl GroupForm {
    pub fn new(
        name: String,
        entries: Vec<GroupEntry>,
        file: Option<std::path::PathBuf>,
        closer: Closer<GroupAnswer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let title = cx.new(|cx| {
            let mut field = TextField::new(cx);
            field.set_text(name, cx);
            field
        });
        let field = |cx: &mut Context<Self>| {
            let field = cx.new(TextField::new);
            cx.subscribe(&field, |this, _, _, cx| this.typed(cx)).detach();
            field
        };
        let (name, address) = (field(cx), field(cx));
        title.focus_handle(cx).focus(window, cx);
        let mut form = Self {
            entries,
            selected: 0,
            title,
            name,
            address,
            file,
            scroll: ScrollHandle::new(),
            closer,
        };
        form.select(0, cx);
        form
    }

    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        self.selected = index;
        let server = self.entries.get(index).map(|entry| &entry.server);
        let name = server.map(|server| server.name.clone()).unwrap_or_default();
        let address = server.map(|server| server.address().to_owned()).unwrap_or_default();
        self.name.update(cx, |field, cx| field.set_text(name, cx));
        self.address.update(cx, |field, cx| field.set_text(address, cx));
        self.scroll.scroll_to_item(index);
        cx.notify();
    }

    fn typed(&mut self, cx: &mut Context<Self>) {
        let read = |field: &Entity<TextField>| field.read(cx).text().trim().to_owned();
        let (name, address) = (read(&self.name), read(&self.address));
        if let Some(entry) = self.entries.get_mut(self.selected) {
            entry.server.name = name;
            entry.server.document.set("full address", Value::Str(address));
        }
        cx.notify();
    }

    fn move_selected(&mut self, down: bool, cx: &mut Context<Self>) {
        let from = self.selected;
        let to = if down { from + 1 } else { from.wrapping_sub(1) };
        if from < self.entries.len() && to < self.entries.len() {
            self.entries.swap(from, to);
            self.select(to, cx);
        }
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.entries.push(GroupEntry {
            server: Server::new(Document::default()),
            picture: None,
            file: None,
            chosen: true,
        });
        self.select(self.entries.len() - 1, cx);
        self.address.focus_handle(cx).focus(window, cx);
    }

    fn chosen(&self) -> impl Iterator<Item = &GroupEntry> {
        self.entries.iter().filter(|entry| entry.chosen)
    }

    /// The first chosen computer without an address, or `None` when the group can be used.
    fn incomplete(&self) -> Option<usize> {
        let empty = |entry: &GroupEntry| {
            let address = entry.server.address().trim();
            let is_wrong = entry.server.protocol.is_ssh() && ssh::split_address(address).is_none();
            entry.chosen && (address.is_empty() || is_wrong)
        };
        self.entries.iter().position(empty)
    }

    fn is_usable(&self) -> bool {
        (1..=Group::MAX_MEMBERS).contains(&self.chosen().count())
    }

    fn group(&self, cx: &App) -> Group {
        let member = |entry: &GroupEntry| {
            let mut server = entry.server.clone();
            // An older version must not take it for a remote desktop.
            if server.protocol.is_ssh()
                && let Some((host, port)) = ssh::split_address(server.address())
            {
                let address = ssh::join_address(host, port);
                server.document.set("full address", Value::Str(address));
            }
            Member {
                server,
                picture: entry.file.clone(),
            }
        };
        Group {
            name: self.title.read(cx).text().trim().to_owned(),
            members: self.chosen().map(member).collect(),
        }
    }

    /// Goes to what is missing. Returns whether nothing is.
    fn check(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(index) = self.incomplete() {
            self.select(index, cx);
            self.address.focus_handle(cx).focus(window, cx);
            return false;
        }
        self.is_usable()
    }

    fn connect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.check(window, cx) {
            let answer = GroupAnswer {
                group: self.group(cx),
                file: None,
            };
            self.closer.close(Some(answer), window, cx);
        }
    }

    /// Back into its file.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // An older version could put a group in an `.rdp` file, which Windows does not read.
        let is_ours = |file: &std::path::PathBuf| {
            file.extension()
                .is_some_and(|end| end.eq_ignore_ascii_case(win::dialogs::OURS))
        };
        if !self.file.as_ref().is_some_and(is_ours) {
            return self.save_as(window, cx);
        }
        if self.check(window, cx) {
            let answer = GroupAnswer {
                group: self.group(cx),
                file: self.file.clone(),
            };
            self.closer.close(Some(answer), window, cx);
        }
    }

    /// The dialog stays when the user does not choose a file: nothing is lost.
    fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.check(window, cx) {
            return;
        }
        let suggested = self.file.clone().unwrap_or_else(|| {
            let name = self.title.read(cx).text().trim().to_owned();
            crate::file_name(if name.is_empty() { tr("Groupe", "Group") } else { &name }, "rrdp").into()
        });
        let owner = win::window::hwnd(window);
        let title = tr("Enregistrer le groupe", "Save the group");
        let chosen = win::dialogs::save_group(owner, title, Some(suggested));
        cx.spawn_in(window, async move |this, cx| {
            let file = match chosen.await {
                Ok(Some(file)) => file,
                Ok(None) => return,
                Err(error) => return log::error!("the file dialog does not open: {error}"),
            };
            _ = this.update_in(cx, |this, window, cx| {
                let answer = GroupAnswer {
                    group: this.group(cx),
                    file: Some(file),
                };
                this.closer.close(Some(answer), window, cx);
            });
        })
        .detach();
    }

    fn row(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let entry = &self.entries[index];
        let server = &entry.server;
        let chosen = checkbox(
            ("in-group", index),
            "",
            entry.chosen,
            true,
            handler(cx, move |this: &mut Self, chosen, _, _| {
                this.entries[index].chosen = chosen;
            }),
            window,
            cx,
        );
        let drawing = match &server.logo {
            Logo::Drawn(name) => name.as_str(),
            Logo::Picture => "",
        };
        let picture = entry.picture.as_ref().filter(|_| server.logo == Logo::Picture);
        let title = if server.title().is_empty() {
            tr("Nouvel ordinateur", "New computer").to_owned()
        } else {
            server.title().to_owned()
        };
        let detail = if server.name.is_empty() {
            ""
        } else {
            server.shown_address()
        };
        let line = |content: String, color| div().flex_1().min_w_0().truncate().child(text(content, color));
        let content = div()
            .w_full()
            .h(theme::dp(ROW))
            .flex()
            .items_center()
            .gap(theme::dp(8.))
            .px(theme::dp(6.))
            .rounded(theme::dp(4.))
            .when(index == self.selected, |row| row.bg(theme::row_hover()))
            .hover(|style| style.bg(theme::row_hover()))
            .child(tile(server.color, drawing, picture, f32::from(theme::dp(22.)), window))
            .child(line(title, theme::text()))
            .child(line(detail.to_owned(), theme::disabled_text()));
        let name = pressable(("computer", index), content, window, cx).on_click(cx.listener(move |this, _, _, cx| {
            this.select(index, cx);
        }));
        div()
            .flex_none()
            .w_full()
            .flex()
            .items_center()
            .gap(theme::dp(4.))
            .child(div().flex_none().w(theme::dp(18.)).child(chosen))
            .child(div().flex_1().min_w_0().child(name))
            .into_any_element()
    }

    /// The look of the selected computer.
    fn details(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let entry = self.entries.get(self.selected)?;
        let mut field = |caption, field: &Entity<TextField>| {
            div().flex_1().min_w_0().child(
                parts::column(3.)
                    .child(label(caption, true, window, cx))
                    .child(field.clone()),
            )
        };
        let name = field(tr("N&om :", "&Name:"), &self.name);
        let address = field(tr("Or&dinateur :", "&Computer:"), &self.address);
        let start = start_box(&entry.server, window, cx, |this: &mut Self, waits| {
            this.entries[this.selected].server.waits = waits;
        });
        let colors = colors(entry.server.color, window, cx, |this: &mut Self, color| {
            this.entries[this.selected].server.color = color;
        });
        let logos = logos(
            &entry.server,
            entry.picture.as_ref(),
            window,
            cx,
            |this: &mut Self, logo| {
                this.entries[this.selected].server.logo = logo;
            },
        );
        Some(
            parts::column(8.)
                .w_full()
                .child(div().w_full().flex().gap(theme::dp(12.)).child(name).child(address))
                .child(start)
                .child(colors)
                .child(logos),
        )
    }
}

impl Render for GroupForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let caption = label(tr("Nom du &groupe :", "&Group name:"), true, window, cx);
        let rows: Vec<_> = (0..self.entries.len())
            .map(|index| self.row(index, window, cx))
            .collect();
        let details = self.details(window, cx);
        let usable = self.is_usable();
        let (first, last) = (self.selected == 0, self.selected + 1 >= self.entries.len());
        let from_file = self.file.is_some();
        let mut push =
            |id: &'static str, caption, default, enabled, action: fn(&mut Self, &mut Window, &mut Context<Self>)| {
                let action = handler(cx, move |this: &mut Self, (), window, cx| action(this, window, cx));
                parts::slot(button(id, caption, default, enabled, action, window, cx))
            };
        let up = push("up", tr("&Monter", "Move &up"), false, !first, |this, _, cx| {
            this.move_selected(false, cx);
        });
        let down = push("down", tr("De&scendre", "Move &down"), false, !last, |this, _, cx| {
            this.move_selected(true, cx);
        });
        let add = push("add", tr("&Ajouter...", "&Add..."), false, true, |this, window, cx| {
            this.add(window, cx);
        });
        let connect = push(
            "connect",
            tr("&Connexion", "C&onnect"),
            false,
            usable,
            |this, window, cx| {
                this.connect(window, cx);
            },
        );
        let save = push(
            "ok",
            if from_file {
                tr("Enregistrer", "Save")
            } else {
                tr("Enregistrer...", "Save...")
            },
            true,
            usable,
            |this, window, cx| {
                this.save(window, cx);
            },
        );
        let save_as = from_file.then(|| {
            push(
                "save-as",
                tr("Enregistrer sous...", "Save as..."),
                false,
                usable,
                |this, window, cx| this.save_as(window, cx),
            )
            .min_w(theme::dp(120.))
        });
        let cancel = push("cancel", tr("Annuler", "Cancel"), false, true, |this, window, cx| {
            this.closer.close(None, window, cx);
        });
        let too_many = self.chosen().count() > Group::MAX_MEMBERS;
        let limit = tr(
            "Un groupe contient 30 ordinateurs au plus.",
            "A group holds 30 computers at most.",
        );
        let intro = tr(
            "Cochez les ordinateurs à mettre dans le fichier. Les mots de passe n’y sont jamais.",
            "Tick the computers to put in the file. The passwords are never in it.",
        );
        let list = scroll_list("computers", &self.scroll, rows, window, cx).h(theme::dp(LIST));
        parts::column(0.)
            .child(
                parts::message_body(10.)
                    .child(parts::column(3.).w_full().child(caption).child(self.title.clone()))
                    .child(text(intro, theme::text()))
                    .child(list)
                    .child(div().flex().gap(theme::dp(8.)).children([up, down, add]))
                    .children(details)
                    .when(too_many, |body| body.child(text(limit, theme::text()))),
            )
            .child(
                parts::bar()
                    .child(connect)
                    .child(div().flex_1())
                    .children(save_as)
                    .children([save, cancel]),
            )
    }
}

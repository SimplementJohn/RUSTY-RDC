//! The saved servers: a page of cards. A click connects; the rest is in the menu of each card.

use std::rc::Rc;

use gpui_kit::{prelude::FluentBuilder as _, *};
use rdpfile::{Logo, Server};
use ui_kit::{
    i18n::tr,
    theme,
    tile::{Picture, tile},
    widgets::{Popup, button, button_width, file_kinds, hint_view, label, popup, pressable, scroll_list},
};
use win::icons::Icon;

use crate::{
    Launcher, LauncherEvent,
    layout::{button_row, y},
    pages::{group, page, paragraph_about_files, picture},
};

/// What a card shows.
#[derive(Clone)]
pub struct Card {
    pub server: Server,
    /// Of a server with [`Logo::Picture`].
    pub picture: Option<Picture>,
}

impl Card {
    pub fn tile(&self, size: f32, window: &Window) -> Div {
        let drawing = match &self.server.logo {
            Logo::Drawn(name) => name,
            Logo::Picture => "",
        };
        tile(self.server.color, drawing, self.picture.as_ref(), size, window)
    }

    fn matches(&self, search: &str) -> bool {
        let username = self.server.document.str("username").unwrap_or_default();
        let tags = self.server.tags.iter().map(String::as_str);
        [&self.server.name, self.server.address(), username, &self.server.note]
            .into_iter()
            .chain(tags)
            .any(|text| text.to_lowercase().contains(search))
    }
}

/// The open menu of a card.
pub(crate) struct Menu {
    id: String,
    at: Point<Pixels>,
    highlighted: Option<usize>,
    /// The card, which gets the keys. Without it the menu closes.
    focus: Option<FocusHandle>,
    scroll: ScrollHandle,
}

type Action = (&'static str, fn(String) -> LauncherEvent);

/// The menu of a card. `in_file`: a file has no favourites, but says who starts with it.
fn actions(server: Option<&Server>, in_file: bool) -> [Action; 6] {
    let (favorite, waits) = server.map_or((false, false), |server| (server.favorite, server.waits));
    let mark: Action = match (in_file, favorite, waits) {
        (true, _, true) => (
            tr("Lancer à l’ouverture", "Start with the file"),
            LauncherEvent::StartServer,
        ),
        (true, _, false) => (
            tr("Ne pas lancer à l’ouverture", "Do not start with the file"),
            LauncherEvent::StartServer,
        ),
        (false, true, _) => (
            tr("Retirer des favoris", "Remove from favourites"),
            LauncherEvent::FavoriteServer,
        ),
        (false, false, _) => (
            tr("Ajouter aux favoris", "Add to favourites"),
            LauncherEvent::FavoriteServer,
        ),
    };
    [
        (tr("Connexion", "Connect"), LauncherEvent::ConnectServer),
        (tr("Modifier...", "Edit..."), LauncherEvent::EditServer),
        mark,
        (tr("Dupliquer", "Duplicate"), LauncherEvent::DuplicateServer),
        (
            tr("Enregistrer en fichier...", "Save as a file..."),
            LauncherEvent::ExportServer,
        ),
        (tr("Supprimer...", "Delete..."), LauncherEvent::DeleteServer),
    ]
}

/// What the mouse carries, and its picture.
#[derive(Clone)]
struct Dragged(Card);

impl Render for Dragged {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        self.0.tile(f32::from(theme::dp(32.)), window).opacity(0.85)
    }
}

const WIDTH: f32 = 384.;
const HEIGHT: f32 = 310.;
const CARD: (f32, f32) = (168., 46.);
const GAP: f32 = 6.;

impl Launcher {
    pub fn set_servers(&mut self, servers: Vec<Card>, cx: &mut Context<Self>) {
        self.servers = servers;
        self.menu = None;
        // The last one with it is gone.
        self.tag = self.tag.take().filter(|tag| self.tags().contains(tag));
        cx.notify();
    }

    fn searched(&self, cx: &App) -> String {
        self.search.read(cx).text().trim().to_owned()
    }

    /// Of every server, in the order of the alphabet.
    pub(crate) fn tags(&self) -> Vec<String> {
        let mut tags: Vec<_> = self
            .servers
            .iter()
            .flat_map(|card| &card.server.tags)
            .cloned()
            .collect();
        tags.sort_by_cached_key(|tag| tag.to_lowercase());
        tags.dedup_by_key(|tag| tag.to_lowercase());
        tags
    }

    /// The favourites first.
    pub(crate) fn found(&self, search: &str) -> Vec<&Card> {
        let search = search.to_lowercase();
        let tagged = |card: &&Card| {
            let tag = self.tag.as_ref().map(|tag| tag.to_lowercase());
            tag.is_none_or(|tag| card.server.tags.iter().any(|own| own.to_lowercase() == tag))
        };
        let mut found: Vec<_> = self
            .servers
            .iter()
            .filter(|card| card.matches(&search))
            .filter(tagged)
            .collect();
        found.sort_by_key(|card| !card.server.favorite);
        found
    }

    /// One button for each tag, on a line that scrolls.
    fn tags_line(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let tags = self.tags();
        if tags.is_empty() {
            return None;
        }
        let every = std::iter::once(None).chain(tags.into_iter().map(Some));
        let buttons: Vec<_> = every
            .enumerate()
            .map(|(index, tag)| {
                let on = self.tag == tag;
                let name = tag.clone().unwrap_or_else(|| tr("Tous", "All").into());
                let content = div()
                    .flex_none()
                    .px(theme::dp(8.))
                    .py(theme::dp(1.))
                    .rounded_full()
                    .border_1()
                    .border_color(if on {
                        theme::focus_border()
                    } else {
                        theme::control_border()
                    })
                    .bg(if on { theme::button_hover() } else { theme::control() })
                    .hover(|style| style.border_color(theme::focus_border()))
                    .child(line(name, theme::text()).max_w(theme::dp(140.)));
                pressable(("tag", index), content, window, cx)
                    .flex_none()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.tag.clone_from(&tag);
                        this.menu = None;
                        cx.notify();
                    }))
            })
            .collect();
        Some(
            div()
                .id("tags")
                .flex_none()
                .mt(theme::dp(4.))
                .flex()
                .gap(theme::dp(4.))
                .overflow_x_scroll()
                .children(buttons)
                .into_any_element(),
        )
    }

    /// "Connect" goes where the highlighted card says: the first one found, else the computer that was typed.
    pub(crate) fn can_connect_from_servers(&self, cx: &App) -> bool {
        !self.searched(cx).is_empty()
    }

    pub(crate) fn connect_from_servers(&mut self, cx: &mut Context<Self>) {
        let search = self.searched(cx);
        if search.is_empty() {
            return;
        }
        match self.found(&search).first().map(|card| card.server.id.clone()) {
            Some(id) => cx.emit(LauncherEvent::ConnectServer(id)),
            None => cx.emit(LauncherEvent::ConnectTo(search)),
        }
    }

    fn move_server(&mut self, moved: &str, to: &str, cx: &mut Context<Self>) {
        let place = |id: &str| self.servers.iter().position(|card| card.server.id == id);
        let (Some(from), Some(to)) = (place(moved), place(to)) else {
            return;
        };
        if from == to {
            return;
        }
        let card = self.servers.remove(from);
        self.servers.insert(to, card);
        let ids = self.servers.iter().map(|card| card.server.id.clone()).collect();
        cx.emit(LauncherEvent::OrderServers(ids));
        cx.notify();
    }

    fn actions(&self, id: &str) -> [Action; 6] {
        let mut servers = self.servers.iter().map(|card| &card.server);
        actions(servers.find(|server| server.id == id), self.file.is_some())
    }

    fn open_menu(&mut self, id: String, at: Point<Pixels>, highlighted: Option<usize>, cx: &mut Context<Self>) {
        self.menu = Some(Menu {
            id,
            at,
            highlighted,
            focus: None,
            scroll: ScrollHandle::new(),
        });
        cx.notify();
    }

    fn pick(&mut self, action: usize, cx: &mut Context<Self>) {
        if let Some(menu) = self.menu.take()
            && let Some((_, event)) = self.actions(&menu.id).get(action)
        {
            cx.emit(event(menu.id));
        }
        cx.notify();
    }

    /// The keys of the open menu.
    fn menu_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let last = actions(None, self.file.is_some()).len() - 1;
        let Some(menu) = &mut self.menu else { return };
        match (event.keystroke.key.as_str(), menu.highlighted) {
            ("down", at) => menu.highlighted = Some(at.map_or(0, |at| if at == last { 0 } else { at + 1 })),
            ("up", at) => menu.highlighted = Some(at.filter(|at| *at > 0).map_or(last, |at| at - 1)),
            ("enter" | "space", Some(at)) => self.pick(at, cx),
            ("escape", _) => self.menu = None,
            _ => {}
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(crate) fn servers_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let search = self.searched(cx);
        let found: Vec<Card> = self.found(&search).into_iter().cloned().collect();
        let mut cards = Vec::with_capacity(found.len() + 1);
        for (index, card) in found.iter().enumerate() {
            let highlighted = index == 0 && !search.is_empty();
            cards.push(self.card(card, highlighted, window, cx));
        }
        if search.is_empty() {
            cards.push(add_card(window, cx));
            if self.file.is_some() {
                cards.push(saved_card(window, cx));
            } else {
                if !self.servers.is_empty() {
                    cards.push(group_card(window, cx));
                }
                cards.push(import_card(window, cx));
            }
        } else {
            cards.push(typed_card(search, found.is_empty(), window, cx));
        }
        if let Some(menu) = &mut self.menu {
            let focused = window.focused(cx);
            if menu.focus.is_some() && menu.focus != focused {
                self.menu = None;
            } else {
                menu.focus = focused;
            }
        }
        let tags = self.tags_line(window, cx);
        let menu = self.menu.as_ref().map(|menu| {
            let names = self.actions(&menu.id).into_iter().map(|(name, _)| name.into());
            let (pick, dismiss) = (cx.entity(), cx.entity());
            popup(
                Popup {
                    id: "server-menu".into(),
                    options: &names.collect::<Vec<SharedString>>(),
                    highlighted: menu.highlighted,
                    owner: Bounds::new(menu.at, size(theme::dp(140.), px(0.))),
                    scroll: &menu.scroll,
                    on_pick: Rc::new(move |index, _, cx| pick.update(cx, |this, cx| this.pick(index, cx))),
                    on_dismiss: Rc::new(move |(), _, cx| {
                        dismiss.update(cx, |this, cx| {
                            this.menu = None;
                            cx.notify();
                        });
                    }),
                },
                window,
            )
        });
        let caption = tr(
            "&Rechercher, ou nom d’un ordinateur\u{a0}:",
            "&Search, or name of a computer:",
        );
        let mut page = div()
            .relative()
            .w(theme::dp(WIDTH))
            .h(theme::dp(HEIGHT))
            .flex()
            .flex_col()
            .gap(theme::dp(4.))
            .pt(theme::dp(8.))
            .px(theme::dp(8.));
        if self.menu.is_some() {
            page = page.capture_key_down(cx.listener(Self::menu_key));
        }
        let cards = div()
            .flex()
            .flex_wrap()
            .gap(theme::dp(GAP))
            .children(cards)
            .into_any_element();
        let list = scroll_list("servers", &self.list, [cards], window, cx);
        page.child(div().flex_none().child(label(caption, !self.busy, window, cx)))
            .child(div().flex_none().h(theme::dp(23.)).child(self.search.clone()))
            .children(tags)
            .child(list.flex_1().min_h_0().mt(theme::dp(4.)))
            .child(self.files(window, cx))
            .children(menu)
    }

    /// All the servers in one file, with the buttons of the General tab.
    fn files(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        // Their access keys are those of the General tab; here one of them is that of the search field.
        let plain = |label: &str| label.replace('&', "");
        page()
            .flex_none()
            .h(y(49))
            .child(group((0, 0, 245, 49), tr("Fichier de serveurs", "File of servers")))
            .child(picture(11, 12, Icon::ConnectionFile, window))
            .child(paragraph_about_files(
                (41, 11, 200, 16),
                if self.file.is_some() {
                    tr(
                        "Allumez ceux à lancer à l’ouverture du .rrdp. Les autres attendent un clic dans le dock.",
                        "Turn on those that start with the .rrdp. The others wait for a click in the dock.",
                    )
                } else {
                    tr(
                        "Enregistrez tous vos serveurs dans un seul fichier .rrdp, ou ouvrez un fichier .rrdp ou .rdp.",
                        "Save all your servers in one .rrdp file, or open a .rrdp or .rdp file.",
                    )
                },
            ))
            .child(button_row((41, 30, 196, 14), {
                let save = plain(tr("En&registrer sous...", "Sa&ve As..."));
                let open = plain(tr("Ou&vrir...", "Op&en..."));
                let can_save = !self.busy && !self.servers.is_empty();
                [
                    (
                        "save-servers",
                        save,
                        can_save,
                        Self::send(cx, || LauncherEvent::MakeGroup),
                    ),
                    ("open-file", open, !self.busy, Self::send(cx, || LauncherEvent::Open)),
                ]
                .map(|(id, label, enabled, action)| {
                    let button = button(id, &label, false, enabled, action, window, cx);
                    (button_width(&label, window), button)
                })
            }))
    }

    fn card(&self, card: &Card, highlighted: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let server = &card.server;
        let id = server.id.clone();
        // Without a name, the address is the title already.
        let detail = if server.name.is_empty() {
            server.document.str("username").unwrap_or_default()
        } else {
            server.shown_address()
        };
        let detail = if server.protocol.is_ssh() {
            // First: the end of a long line is cut.
            ["SSH", detail]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · ")
        } else {
            detail.to_owned()
        };
        let title = if server.favorite {
            format!("★ {}", server.title())
        } else {
            server.title().to_owned()
        };
        let group = SharedString::from(format!("server-{id}"));
        let more = {
            let id = id.clone();
            let clicked = cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.open_menu(id.clone(), event.position(), None, cx);
                cx.stop_propagation();
            });
            div()
                .id("more")
                .absolute()
                .top(theme::dp(3.))
                .right(theme::dp(3.))
                .w(theme::dp(18.))
                .h(theme::dp(16.))
                .rounded(theme::dp(4.))
                .flex()
                .items_center()
                .justify_center()
                .gap(theme::dp(2.))
                .invisible()
                .group_hover(group.clone(), |style| style.visible())
                .hover(|style| style.bg(theme::row_hover()))
                .on_click(clicked)
                // Drawn: the dots of a font are not in the middle of their line.
                .children([(); 3].map(|()| div().size(theme::dp(2.)).rounded_full().bg(theme::text())))
        };
        let start = self.file.is_some().then(|| start_switch(&id, !server.waits, cx));
        let content = face(highlighted)
            .group(group)
            .child(card.tile(f32::from(theme::dp(30.)), window))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(line(title, theme::text()).pr(theme::dp(16.)))
                    .child(line(detail, theme::disabled_text()).when(start.is_some(), |line| line.pr(theme::dp(26.)))),
            )
            .children(start)
            .child(more);
        let (connect, menu, keys, target) = (id.clone(), id.clone(), id.clone(), id);
        let note = SharedString::from(server.note.clone());
        pressable(SharedString::from(format!("card-{}", server.id)), content, window, cx)
            .when(!note.is_empty(), |card| {
                card.tooltip(move |_, cx| hint_view(note.clone(), cx))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.busy {
                    cx.emit(LauncherEvent::ConnectServer(connect.clone()));
                }
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.open_menu(menu.clone(), event.position, None, cx);
                }),
            )
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                let id = keys.clone();
                match (event.keystroke.key.as_str(), event.keystroke.modifiers.shift) {
                    ("f2", false) => cx.emit(LauncherEvent::EditServer(id)),
                    ("delete", false) => cx.emit(LauncherEvent::DeleteServer(id)),
                    ("menu", _) | ("f10", true) => {
                        // The mouse is elsewhere: in the middle of the window.
                        let middle = window.viewport_size() / 2.;
                        this.open_menu(id, point(middle.width, middle.height), Some(0), cx);
                    }
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_drag(Dragged(card.clone()), |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .drag_over::<Dragged>(|style, _, _, _| style.bg(theme::row_hover()))
            .on_drop(cx.listener(move |this, dragged: &Dragged, _, cx| {
                this.move_server(&dragged.0.server.id, &target, cx);
            }))
            .into_any_element()
    }
}

/// Whether a computer starts with its file. The menu of the card does the same for the keyboard.
fn start_switch(id: &str, on: bool, cx: &mut Context<Launcher>) -> impl IntoElement + use<> {
    let hint = if on {
        tr("Se lance à l’ouverture du fichier", "Starts when the file opens")
    } else {
        tr(
            "Attend un clic dans le dock à l’ouverture du fichier",
            "Waits for a click in the dock when the file opens",
        )
    };
    let server = id.to_owned();
    let knob = div()
        .size(theme::dp(8.))
        .rounded_full()
        .bg(if on { theme::on_accent() } else { theme::mark_border() });
    div()
        .id("start")
        .absolute()
        .bottom(theme::dp(5.))
        .right(theme::dp(5.))
        .p(theme::dp(2.))
        .tooltip(move |_, cx| hint_view(hint, cx))
        .on_click(cx.listener(move |_, _, _, cx| {
            cx.emit(LauncherEvent::StartServer(server.clone()));
            cx.stop_propagation();
        }))
        .child(
            div()
                .w(theme::dp(24.))
                .h(theme::dp(14.))
                .px(theme::dp(2.))
                .flex()
                .items_center()
                .rounded_full()
                .border_1()
                .map(|switch| {
                    if on {
                        switch.justify_end().bg(theme::accent()).border_color(theme::accent())
                    } else {
                        switch.bg(theme::mark()).border_color(theme::mark_border())
                    }
                })
                .child(knob),
        )
}

/// The box every card has.
fn face(highlighted: bool) -> Div {
    let border = if highlighted {
        theme::focus_border()
    } else {
        theme::control_border()
    };
    div()
        .relative()
        .w(theme::dp(CARD.0))
        .h(theme::dp(CARD.1))
        .flex()
        .items_center()
        .gap(theme::dp(8.))
        .px(theme::dp(8.))
        .rounded(theme::dp(6.))
        .border_1()
        .border_color(border)
        .bg(theme::control())
        .hover(|style| style.bg(theme::button_hover()).border_color(theme::focus_border()))
}

/// One line, cut with an ellipsis, with `.rdp` and `.rrdp` in bold.
fn line_about_files(text: &'static str) -> Div {
    let bold = file_kinds(text)
        .into_iter()
        .map(|range| (range, FontWeight::BOLD.into()));
    one_line(theme::disabled_text()).child(StyledText::new(text).with_highlights(bold))
}

/// One line, cut with an ellipsis.
fn line(text: impl Into<SharedString>, color: Rgba) -> Div {
    one_line(color).child(text.into())
}

fn one_line(color: Rgba) -> Div {
    div()
        .w_full()
        .truncate()
        .font_family(theme::font())
        .text_size(theme::text_size())
        .line_height(theme::line_height())
        .text_color(color)
}

fn sign(text: &'static str) -> Div {
    div()
        .flex_none()
        .size(theme::dp(30.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::dp(7.))
        .border_1()
        .border_color(theme::control_border())
        .font_family(theme::font())
        .text_size(theme::dp(18.))
        .text_color(theme::link())
        .child(text)
}

fn add_card(window: &mut Window, cx: &mut Context<Launcher>) -> AnyElement {
    let content = face(false).child(sign("+")).child(
        div()
            .flex_1()
            .min_w_0()
            .child(line(tr("Ajouter un serveur...", "Add a server..."), theme::text())),
    );
    pressable("add-server", content, window, cx)
        .on_click(cx.listener(|_, _, _, cx| cx.emit(LauncherEvent::AddServer)))
        .into_any_element()
}

fn group_card(window: &mut Window, cx: &mut Context<Launcher>) -> AnyElement {
    let content = face(false).child(sign("≡")).child(
        div()
            .flex_1()
            .min_w_0()
            .child(line(tr("Créer un groupe...", "Make a group..."), theme::text()))
            .child(line_about_files(tr("Plusieurs dans un .rrdp", "Several in one .rrdp"))),
    );
    pressable("make-group", content, window, cx)
        .on_click(cx.listener(|_, _, _, cx| cx.emit(LauncherEvent::MakeGroup)))
        .into_any_element()
}

fn import_card(window: &mut Window, cx: &mut Context<Launcher>) -> AnyElement {
    let content = face(false).child(sign("↓")).child(
        div()
            .flex_1()
            .min_w_0()
            .child(line(tr("Importer...", "Import..."), theme::text()))
            .child(line_about_files("RDCMan, mRemoteNG, .rdp")),
    );
    pressable("import-servers", content, window, cx)
        .on_click(cx.listener(|_, _, _, cx| cx.emit(LauncherEvent::ImportServers)))
        .into_any_element()
}

fn saved_card(window: &mut Window, cx: &mut Context<Launcher>) -> AnyElement {
    let content = face(false).child(sign("≡")).child(
        div()
            .flex_1()
            .min_w_0()
            .child(line(tr("Depuis mes serveurs...", "From my servers..."), theme::text()))
            .child(line(
                tr("Ajoutés à ce fichier", "Added to this file"),
                theme::disabled_text(),
            )),
    );
    pressable("saved-servers", content, window, cx)
        .on_click(cx.listener(|_, _, _, cx| cx.emit(LauncherEvent::AddSavedServers)))
        .into_any_element()
}

fn typed_card(address: String, highlighted: bool, window: &mut Window, cx: &mut Context<Launcher>) -> AnyElement {
    let content = face(highlighted).child(sign("›")).child(
        div()
            .flex_1()
            .min_w_0()
            .child(line(tr("Se connecter à", "Connect to"), theme::disabled_text()))
            .child(line(address.clone(), theme::text())),
    );
    pressable("typed", content, window, cx)
        .on_click(cx.listener(move |this, _, _, cx| {
            if !this.busy {
                cx.emit(LauncherEvent::ConnectTo(address.clone()));
            }
        }))
        .into_any_element()
}

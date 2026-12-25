//! What opens beside the dock: one thing at a time.

use std::sync::Arc;

use gpui_kit::*;
use ui_kit::{i18n::tr, theme};

use crate::{Button, Dock, DockEvent, Remote, button_hint, geometry::Area};

const ROW: f32 = 34.;
const PAD: f32 = 6.;
/// More saved servers scroll.
const MOST: usize = 9;
const PICTURE: (f32, f32) = (224., 126.);

pub(crate) enum Panel {
    /// The mouse is on a session.
    Preview {
        id: u64,
        picture: Option<Arc<RenderImage>>,
    },
    /// `open`: with a session, not only a place in the group.
    Menu {
        id: u64,
        open: bool,
        /// The remote computer is a Windows that listens.
        windows: bool,
    },
    /// The saved servers, and any other computer.
    Servers,
    Hint(Button),
}

impl Panel {
    pub fn session(&self) -> Option<u64> {
        match self {
            Self::Preview { id, .. } | Self::Menu { id, .. } => Some(*id),
            _ => None,
        }
    }

    pub fn button(&self) -> Option<Button> {
        match self {
            Self::Servers => Some(Button::Add),
            Self::Hint(button) => Some(*button),
            _ => None,
        }
    }

    /// The user opened it with a click.
    pub fn is_menu(&self) -> bool {
        matches!(self, Self::Menu { .. } | Self::Servers)
    }

    pub fn height(&self, servers: usize) -> f32 {
        match self {
            Self::Preview { picture, .. } => 2. * PAD + 38. + picture.as_ref().map_or(0., |_| PICTURE.1 + 6.),
            Self::Menu { open, windows, .. } => {
                let rows = match (open, windows) {
                    (false, _) => 2.,
                    (true, false) => 3.,
                    (true, true) => 9.,
                };
                2. * PAD + rows * ROW
            }
            Self::Servers => 2. * PAD + (servers.min(MOST) + 1) as f32 * ROW,
            Self::Hint(_) => 32.,
        }
    }
}

fn line(text: impl Into<SharedString>, color: Rgba) -> Div {
    div()
        .w_full()
        .truncate()
        .text_size(px(12.))
        .line_height(px(17.))
        .text_color(color)
        .child(text.into())
}

fn row(id: impl Into<ElementId>, icon: impl IntoElement, text: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .w_full()
        .h(px(ROW))
        .px(px(8.))
        .flex()
        .items_center()
        .gap(px(10.))
        .rounded(px(6.))
        .hover(|style| style.bg(theme::dock_hover()))
        .child(div().flex_none().w(px(22.)).flex().justify_center().child(icon))
        .child(div().flex_1().min_w_0().child(line(text, theme::on_dock())))
}

fn glyph(code: &'static str) -> Div {
    div().font_family(ui_kit::fonts::SYMBOLS).text_size(px(13.)).child(code)
}

impl Dock {
    pub(crate) fn panel_view(
        &self,
        area: Area,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let content: Vec<AnyElement> = match self.panel.as_ref()? {
            Panel::Preview { id, picture } => {
                let item = self.items.iter().find(|item| item.id == *id)?;
                let state = if !item.open {
                    tr("Fermé : cliquez pour vous connecter", "Closed: click to connect").into()
                } else if item.connected {
                    item.address.clone()
                } else if item.ssh {
                    tr("Connexion perdue", "Connection lost").into()
                } else {
                    tr("Reconnexion...", "Reconnecting...").into()
                };
                let texts = div()
                    .px(px(6.))
                    .pt(px(2.))
                    .child(line(item.name.clone(), theme::on_dock()).font_weight(FontWeight::SEMIBOLD))
                    .child(line(state, theme::faint_on_dock()));
                let picture = picture.clone().map(|picture| {
                    img(picture)
                        .w(px(PICTURE.0))
                        .h(px(PICTURE.1))
                        .mt(px(6.))
                        .rounded(px(6.))
                        .object_fit(ObjectFit::Contain)
                });
                vec![div().child(texts).children(picture).into_any_element()]
            }
            Panel::Menu { id, open, windows } => {
                let id = *id;
                let action = |place: usize, code, text, event: fn(u64) -> DockEvent, cx: &mut Context<Self>| {
                    row(("action", place), glyph(code), text)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_panel(None, cx);
                            cx.emit(event(id));
                        }))
                        .into_any_element()
                };
                if !open {
                    vec![
                        action(0, "\u{e7b5}", tr("Connexion", "Connect"), DockEvent::Activate, cx),
                        action(
                            1,
                            "\u{e8bb}",
                            tr("Retirer du dock", "Remove from the dock"),
                            DockEvent::Close,
                            cx,
                        ),
                    ]
                } else {
                    let mut rows = vec![
                        action(0, "\u{e7b5}", tr("Afficher", "Show"), DockEvent::Activate, cx),
                        action(1, "\u{e921}", tr("Réduire", "Minimize"), DockEvent::Minimize, cx),
                        action(2, "\u{e8bb}", tr("Déconnecter", "Disconnect"), DockEvent::Close, cx),
                    ];
                    if *windows {
                        rows.extend([
                            action(
                                3,
                                "\u{e9d9}",
                                tr("Gestionnaire des tâches", "Task Manager"),
                                |id| DockEvent::Remote(id, Remote::TaskManager),
                                cx,
                            ),
                            action(
                                4,
                                "\u{e92e}",
                                tr("Ctrl+Alt+Suppr", "Ctrl+Alt+Del"),
                                |id| DockEvent::Remote(id, Remote::CtrlAltDel),
                                cx,
                            ),
                            action(
                                5,
                                "\u{e72e}",
                                tr("Verrouiller", "Lock"),
                                |id| DockEvent::Remote(id, Remote::Lock),
                                cx,
                            ),
                            action(
                                6,
                                "\u{e7f4}",
                                tr("Passer à 60 images/s...", "Go to 60 fps..."),
                                |id| DockEvent::Remote(id, Remote::Smooth),
                                cx,
                            ),
                            action(
                                7,
                                "\u{e777}",
                                tr("Redémarrer le PC distant...", "Restart the remote PC..."),
                                |id| DockEvent::Remote(id, Remote::Restart),
                                cx,
                            ),
                            action(
                                8,
                                "\u{e7e8}",
                                tr("Éteindre le PC distant...", "Shut down the remote PC..."),
                                |id| DockEvent::Remote(id, Remote::ShutDown),
                                cx,
                            ),
                        ]);
                    }
                    rows
                }
            }
            Panel::Servers => {
                let rows: Vec<_> = self
                    .servers
                    .iter()
                    .enumerate()
                    .map(|(index, server)| {
                        let id = server.id.clone();
                        row(("server", index), server.face.tile(22., window), server.name.clone()).on_click(
                            cx.listener(move |this, _, _, cx| {
                                this.set_panel(None, cx);
                                cx.emit(DockEvent::Connect(id.clone()));
                            }),
                        )
                    })
                    .collect();
                let other = row(
                    "other",
                    glyph("\u{e710}"),
                    tr("Autre ordinateur...", "Other computer..."),
                );
                vec![
                    div()
                        .id("servers")
                        .w_full()
                        .max_h(px(MOST as f32 * ROW))
                        .overflow_y_scroll()
                        .children(rows)
                        .into_any_element(),
                    other
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.set_panel(None, cx);
                            cx.emit(DockEvent::OtherComputer);
                        }))
                        .into_any_element(),
                ]
            }
            Panel::Hint(button) => {
                let text = button_hint(*button, self.place.pinned, self.update.as_ref());
                vec![line(text, theme::on_dock()).px(px(6.)).into_any_element()]
            }
        };
        Some(
            div()
                .absolute()
                .left(px(area.left))
                .top(px(area.top))
                .w(px(area.width))
                .h(px(area.height))
                .p(px(PAD))
                .rounded(px(12.))
                .border_1()
                .border_color(theme::dock_border())
                .bg(theme::dock())
                .children(content),
        )
    }
}

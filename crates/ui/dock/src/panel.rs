//! What opens beside the dock: one thing at a time.

use std::sync::Arc;

use gpui_kit::*;
use ui_kit::{i18n::tr, theme};

use crate::{Button, Dock, DockEvent, Item, Remote, button_hint, geometry::Area};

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
    Menu {
        id: u64,
        menu: Menu,
        split: Option<bool>,
    },
    /// The saved servers, and any other computer.
    Servers,
    Hint(Button),
}

/// What a session offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Menu {
    /// Only a place in the group.
    Closed,
    /// Nobody listens there.
    Lost,
    /// A remote desktop.
    Windows,
    /// A terminal, also one that lost its connection.
    Shell { connected: bool },
}

type Line = (&'static str, &'static str, fn(u64) -> DockEvent);

impl Menu {
    pub fn of(item: &Item) -> Self {
        match (item.open, item.ssh, item.connected) {
            (false, ..) => Self::Closed,
            (true, true, connected) => Self::Shell { connected },
            (true, false, true) => Self::Windows,
            (true, false, false) => Self::Lost,
        }
    }

    /// A symbol, a text, and what a click asks for.
    /// `split`: see [`Item::split`].
    pub fn lines(self, split: Option<bool>) -> Vec<Line> {
        if self == Self::Closed {
            return vec![
                ("\u{e7b5}", tr("Connexion", "Connect"), DockEvent::Activate),
                (
                    "\u{e8bb}",
                    tr("Retirer du dock", "Remove from the dock"),
                    DockEvent::Close,
                ),
            ];
        }
        let mut lines: Vec<Line> = vec![
            ("\u{e7b5}", tr("Afficher", "Show"), DockEvent::Activate),
            ("\u{e921}", tr("Réduire", "Minimize"), DockEvent::Minimize),
            ("\u{e8bb}", tr("Déconnecter", "Disconnect"), DockEvent::Close),
        ];
        match split {
            Some(false) => lines.insert(1, ("\u{e89f}", tr("Écran partagé", "Split screen"), DockEvent::Split)),
            Some(true) => {
                let text = tr("Retirer de l’écran partagé", "Remove from the split screen");
                lines.insert(1, ("\u{e89f}", text, DockEvent::Unsplit));
            }
            None => {}
        }
        match self {
            Self::Closed | Self::Lost => {}
            Self::Windows => lines.extend::<[Line; 6]>([
                ("\u{e9d9}", tr("Gestionnaire des tâches", "Task Manager"), |id| {
                    DockEvent::Remote(id, Remote::TaskManager)
                }),
                ("\u{e92e}", tr("Ctrl+Alt+Suppr", "Ctrl+Alt+Del"), |id| {
                    DockEvent::Remote(id, Remote::CtrlAltDel)
                }),
                ("\u{e72e}", tr("Verrouiller", "Lock"), |id| {
                    DockEvent::Remote(id, Remote::Lock)
                }),
                ("\u{e7f4}", tr("Passer à 60 images/s...", "Go to 60 fps..."), |id| {
                    DockEvent::Remote(id, Remote::Smooth)
                }),
                (
                    "\u{e777}",
                    tr("Redémarrer le PC distant...", "Restart the remote PC..."),
                    |id| DockEvent::Remote(id, Remote::Restart),
                ),
                (
                    "\u{e7e8}",
                    tr("Éteindre le PC distant...", "Shut down the remote PC..."),
                    |id| DockEvent::Remote(id, Remote::ShutDown),
                ),
            ]),
            Self::Shell { connected } => {
                lines.push(("\u{e72c}", tr("Reconnecter", "Reconnect"), |id| {
                    DockEvent::Remote(id, Remote::Reconnect)
                }));
                if connected {
                    lines.extend::<[Line; 7]>([
                        ("\u{f12b}", tr("Fichiers", "Files"), |id| {
                            DockEvent::Remote(id, Remote::Files)
                        }),
                        ("\u{e946}", tr("Infos système", "System information"), |id| {
                            DockEvent::Remote(id, Remote::Information)
                        }),
                        ("\u{e9d9}", tr("Processus", "Processes"), |id| {
                            DockEvent::Remote(id, Remote::Processes)
                        }),
                        ("\u{e8a5}", tr("Suivre le journal", "Follow the log"), |id| {
                            DockEvent::Remote(id, Remote::Log)
                        }),
                        (
                            "\u{e896}",
                            tr("Mettre à jour les paquets", "Update the packages"),
                            |id| DockEvent::Remote(id, Remote::Update),
                        ),
                        (
                            "\u{e777}",
                            tr("Redémarrer le serveur...", "Restart the server..."),
                            |id| DockEvent::Remote(id, Remote::Restart),
                        ),
                        (
                            "\u{e7e8}",
                            tr("Éteindre le serveur...", "Shut down the server..."),
                            |id| DockEvent::Remote(id, Remote::ShutDown),
                        ),
                    ]);
                }
            }
        }
        lines
    }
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
            Self::Menu { menu, split, .. } => 2. * PAD + menu.lines(*split).len() as f32 * ROW,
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
            Panel::Menu { id, menu, split } => {
                let id = *id;
                let lines = menu.lines(*split).into_iter().enumerate();
                lines
                    .map(|(place, (code, text, event))| {
                        row(("action", place), glyph(code), text)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.set_panel(None, cx);
                                cx.emit(event(id));
                            }))
                            .into_any_element()
                    })
                    .collect()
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
                let text = button_hint(*button, self);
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

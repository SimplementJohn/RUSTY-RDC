//! Charts of the stats that stay on the screen, without a word, once the panel is closed.

use gpui_kit::{prelude::FluentBuilder, *};
use ui_kit::{i18n::tr, theme, widgets::Handler};

use crate::stats::{self, History};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Graph {
    Ping,
    Lost,
    Traffic,
    Pictures,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    /// Away from the connection bar and the buttons of the remote windows.
    #[default]
    BottomRight,
}

/// In the order of the panel, with the names in the saved preference.
const GRAPHS: [(Graph, &str); 4] = [
    (Graph::Ping, "ping"),
    (Graph::Lost, "lost"),
    (Graph::Traffic, "traffic"),
    (Graph::Pictures, "pictures"),
];
const CORNERS: [(Corner, &str); 4] = [
    (Corner::TopLeft, "top-left"),
    (Corner::TopRight, "top-right"),
    (Corner::BottomLeft, "bottom-left"),
    (Corner::BottomRight, "bottom-right"),
];

const WIDTH: f32 = 190.;
const HEIGHT: f32 = 38.;
/// Over the task bar of the remote computer.
const TASK_BAR: f32 = 56.;

/// Which charts stay, and where.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pins {
    graphs: [bool; GRAPHS.len()],
    corner: Corner,
}

impl Pins {
    /// From the saved preference. What it does not know is left out.
    pub fn read(text: &str) -> Self {
        let mut pins = Self::default();
        for word in text.split(' ') {
            if let Some(index) = GRAPHS.iter().position(|(_, name)| *name == word) {
                pins.graphs[index] = true;
            }
            if let Some((corner, _)) = CORNERS.iter().find(|(_, name)| *name == word) {
                pins.corner = *corner;
            }
        }
        pins
    }

    pub fn write(self) -> String {
        let graphs = GRAPHS.iter().zip(self.graphs).filter(|(_, on)| *on);
        let corner = CORNERS.iter().filter(|(corner, _)| *corner == self.corner);
        let names: Vec<_> = graphs
            .map(|((_, name), _)| *name)
            .chain(corner.map(|(_, name)| *name))
            .collect();
        names.join(" ")
    }

    pub fn any(self) -> bool {
        self.graphs.contains(&true)
    }

    pub fn has(self, graph: Graph) -> bool {
        self.graphs[graph as usize]
    }

    pub fn toggled(mut self, graph: Graph) -> Self {
        self.graphs[graph as usize] ^= true;
        self
    }
}

/// The pin beside the title of a chart.
pub fn button(graph: Graph, pins: Pins, set: &Handler<Pins>) -> impl IntoElement + use<> {
    let on = pins.has(graph);
    let set = set.clone();
    div()
        .id(("pin", graph as usize))
        .flex_none()
        .size(px(20.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(4.))
        .font_family(ui_kit::fonts::SYMBOLS)
        .text_size(px(11.))
        .font_weight(FontWeight::NORMAL)
        .text_color(if on {
            theme::stats_first()
        } else {
            theme::disabled_text()
        })
        .when(on, |pin| pin.bg(theme::row_hover()))
        .hover(|style| style.bg(theme::row_hover()).text_color(theme::text()))
        .tooltip(move |_, cx| {
            let text = if on {
                tr("Retirer ce graphique de l’écran", "Take this chart off the screen")
            } else {
                tr("Garder ce graphique à l’écran", "Keep this chart on the screen")
            };
            ui_kit::widgets::hint_view(text, cx)
        })
        .on_click(move |_, window, cx| set(pins.toggled(graph), window, cx))
        .child(if on { "\u{e840}" } else { "\u{e718}" })
}

/// Four small screens, each with the place it stands for.
pub fn corners(pins: Pins, set: &Handler<Pins>) -> impl IntoElement + use<> {
    let choices = CORNERS.map(|(corner, name)| {
        let on = pins.corner == corner;
        let color = if on {
            theme::stats_first()
        } else {
            theme::disabled_text()
        };
        let set = set.clone();
        let mark = at_corner(
            div().absolute().w(px(8.)).h(px(5.)).rounded(px(1.)).bg(color),
            corner,
            2.,
            2.,
        );
        div()
            .id(name)
            .relative()
            .w(px(26.))
            .h(px(17.))
            .rounded(px(3.))
            .border_1()
            .border_color(color)
            .hover(|style| style.bg(theme::row_hover()))
            .on_click(move |_, window, cx| set(Pins { corner, ..pins }, window, cx))
            .child(mark)
    });
    div().flex().gap(px(5.)).children(choices)
}

fn at_corner(place: Div, corner: Corner, side: f32, bottom: f32) -> Div {
    match corner {
        Corner::TopLeft => place.top(px(side)).left(px(side)),
        Corner::TopRight => place.top(px(side)).right(px(side)),
        Corner::BottomLeft => place.bottom(px(bottom)).left(px(side)),
        Corner::BottomRight => place.bottom(px(bottom)).right(px(side)),
    }
}

/// The charts themselves. The mouse goes through them to the remote computer.
pub fn draw(history: &History, pins: Pins) -> Option<impl IntoElement + use<>> {
    let tiles: Vec<_> = GRAPHS
        .iter()
        .filter(|(graph, _)| pins.has(*graph))
        .map(|(graph, _)| tile(*graph, history))
        .collect();
    let place = div().absolute().w(px(WIDTH)).flex().flex_col().gap(px(4.));
    (!tiles.is_empty()).then(|| at_corner(place, pins.corner, 12., TASK_BAR).children(tiles))
}

fn tile(graph: Graph, history: &History) -> Div {
    let alert = graph == Graph::Lost && history.losses().last() == Some(&true);
    let (icon, chart) = match graph {
        Graph::Ping => ("\u{ec4a}", stats::bare(vec![history.delay()], Vec::new())),
        Graph::Lost => ("\u{e7ba}", stats::ticks(history.losses())),
        Graph::Traffic => ("\u{e8cb}", stats::bare(history.traffic(), Vec::new())),
        Graph::Pictures => ("\u{e714}", stats::bare(vec![history.pictures()], Vec::new())),
    };
    div()
        .w_full()
        .h(px(HEIGHT))
        .flex()
        .items_center()
        .gap(px(8.))
        .px(px(8.))
        .py(px(5.))
        .rounded(px(6.))
        .border_1()
        .border_color(theme::popup_border())
        .bg(theme::pinned_ground())
        .child(
            div()
                .flex_none()
                .font_family(ui_kit::fonts::SYMBOLS)
                .text_size(px(13.))
                .text_color(if alert {
                    theme::stats_lost()
                } else {
                    theme::disabled_text()
                })
                .child(icon),
        )
        .child(div().flex_1().h_full().child(chart))
}

#[cfg(test)]
mod tests {
    use super::{Corner, Graph, Pins};

    #[test]
    fn the_choice_comes_back_as_it_was_saved() {
        let pins = Pins {
            corner: Corner::TopLeft,
            ..Pins::default().toggled(Graph::Lost).toggled(Graph::Pictures)
        };
        assert_eq!(pins.write(), "lost pictures top-left");
        assert_eq!(Pins::read(&pins.write()), pins);
        assert!(!pins.toggled(Graph::Lost).toggled(Graph::Pictures).any());
    }

    #[test]
    fn an_unknown_choice_pins_nothing() {
        for text in ["", "clock", "ping,lost", "  "] {
            assert_eq!(Pins::read(text), Pins::default(), "{text}");
        }
    }
}

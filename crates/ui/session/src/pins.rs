//! Charts of the stats that stay on the screen, without a word, once the panel is closed. The user drags them while it is
//! open.

use std::rc::Rc;

use gpui_kit::{prelude::FluentBuilder, *};
use ui_kit::{charts, i18n::tr, theme, widgets::Handler};

use crate::stats::History;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Graph {
    Ping,
    Lost,
    Traffic,
    Pictures,
}

/// Where the charts are that nobody has moved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Corner {
    TopLeft,
    TopRight,
    /// Away from the connection bar, the panel and the buttons of the remote windows.
    #[default]
    BottomLeft,
    BottomRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Spot {
    /// With the others in the corner.
    Corner,
    /// How far along the room there is, from the left and from the top. At both ends it touches the edge, so a chart is
    /// never outside, whatever the size of the window.
    At(u16, u16),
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
const GAP: f32 = 4.;
const SIDE: f32 = 12.;
/// The far end of a [`Spot`]. Fine enough for the largest screens.
const WHOLE: u16 = 10_000;
/// Over the task bar of the remote computer.
const TASK_BAR: f32 = 56.;

/// Which charts stay, and where.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pins {
    graphs: [Option<Spot>; GRAPHS.len()],
    corner: Corner,
}

impl Pins {
    /// From the saved preference, such as `ping lost@2500,800 bottom-left`. What it does not know is left out.
    pub fn read(text: &str) -> Self {
        let mut pins = Self::default();
        for word in text.split(' ') {
            let (name, spot) = match word.split_once('@') {
                Some((name, place)) => (name, spot(place).unwrap_or(Spot::Corner)),
                None => (word, Spot::Corner),
            };
            if let Some(index) = GRAPHS.iter().position(|(_, known)| *known == name) {
                pins.graphs[index] = Some(spot);
            }
            if let Some((corner, _)) = CORNERS.iter().find(|(_, known)| *known == word) {
                pins.corner = *corner;
            }
        }
        pins
    }

    pub fn write(self) -> String {
        let graphs = GRAPHS.iter().zip(self.graphs);
        let graphs = graphs.filter_map(|((_, name), spot)| {
            Some(match spot? {
                Spot::Corner => (*name).to_owned(),
                Spot::At(x, y) => format!("{name}@{x},{y}"),
            })
        });
        let corner = CORNERS.iter().filter(|(corner, _)| *corner == self.corner);
        let names: Vec<_> = graphs.chain(corner.map(|(_, name)| (*name).to_owned())).collect();
        names.join(" ")
    }

    pub fn any(self) -> bool {
        self.graphs.iter().any(Option::is_some)
    }

    pub fn has(self, graph: Graph) -> bool {
        self.graphs[graph as usize].is_some()
    }

    pub fn toggled(mut self, graph: Graph) -> Self {
        let spot = &mut self.graphs[graph as usize];
        *spot = spot.is_none().then_some(Spot::Corner);
        self
    }

    /// Left and top of each chart, in a window of this size.
    fn places(self, window: (f32, f32)) -> impl Iterator<Item = (Graph, (f32, f32))> {
        let in_corner = self.graphs.iter().filter(|spot| **spot == Some(Spot::Corner)).count();
        let room = room(window);
        let mut place = 0;
        GRAPHS.iter().zip(self.graphs).filter_map(move |((graph, _), spot)| {
            let at = match spot? {
                Spot::At(x, y) => {
                    let along = |part: u16, room: f32| f32::from(part) / f32::from(WHOLE) * room;
                    (along(x, room.0), along(y, room.1))
                }
                Spot::Corner => {
                    let below = place as f32 * (HEIGHT + GAP);
                    let above = (in_corner - 1 - place) as f32 * (HEIGHT + GAP);
                    place += 1;
                    let (left, right) = (SIDE, room.0 - SIDE);
                    let (top, bottom) = (SIDE + below, room.1 - TASK_BAR - above);
                    let (x, y) = match self.corner {
                        Corner::TopLeft => (left, top),
                        Corner::TopRight => (right, top),
                        Corner::BottomLeft => (left, bottom),
                        Corner::BottomRight => (right, bottom),
                    };
                    (x.clamp(0., room.0), y.clamp(0., room.1))
                }
            };
            Some((*graph, at))
        })
    }

    /// Every chart where it is now: moving one must not move those that were in the corner with it.
    fn settled(mut self, window: (f32, f32)) -> Self {
        for (graph, at) in self.places(window) {
            if self.graphs[graph as usize] == Some(Spot::Corner) {
                self.graphs[graph as usize] = Some(at_spot(at, window));
            }
        }
        self
    }
}

fn room(window: (f32, f32)) -> (f32, f32) {
    ((window.0 - WIDTH).max(0.), (window.1 - HEIGHT).max(0.))
}

fn at_spot(at: (f32, f32), window: (f32, f32)) -> Spot {
    let room = room(window);
    // Without room, 0: the cast turns what is no number into it.
    let along = |at: f32, room: f32| ((at / room).clamp(0., 1.) * f32::from(WHOLE)).round() as u16;
    Spot::At(along(at.0, room.0), along(at.1, room.1))
}

fn spot(text: &str) -> Option<Spot> {
    let (x, y) = text.split_once(',')?;
    let part = |text: &str| text.parse::<u16>().ok().map(|part| part.min(WHOLE));
    Some(Spot::At(part(x)?, part(y)?))
}

/// The mouse holds a chart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    graph: Graph,
    /// Where in the chart.
    at: (f32, f32),
}

impl Drag {
    pub fn start(graph: Graph, mouse: Point<Pixels>, pins: Pins, window: Size<Pixels>) -> Option<Self> {
        let (_, place) = pins.places(both(window)).find(|(known, _)| *known == graph)?;
        let at = (mouse.x.as_f32() - place.0, mouse.y.as_f32() - place.1);
        Some(Self { graph, at })
    }

    pub fn moved(self, mouse: Point<Pixels>, pins: Pins, window: Size<Pixels>) -> Pins {
        let window = both(window);
        let mut pins = pins.settled(window);
        let to = (mouse.x.as_f32() - self.at.0, mouse.y.as_f32() - self.at.1);
        if let Some(spot) = &mut pins.graphs[self.graph as usize] {
            *spot = at_spot(to, window);
        }
        pins
    }
}

fn both(size: Size<Pixels>) -> (f32, f32) {
    (size.width.as_f32(), size.height.as_f32())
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

/// Called with the chart and the mouse when a drag starts.
pub type Grab = Rc<dyn Fn(Graph, Point<Pixels>, &mut Window, &mut App)>;

/// The charts themselves. The mouse goes through them to the remote computer, unless `grab` is there: then the user can
/// move them.
pub fn draw(history: &History, pins: Pins, window: Size<Pixels>, grab: Option<&Grab>) -> Vec<impl IntoElement + use<>> {
    let places = pins.places(both(window));
    places
        .map(|(graph, (left, top))| {
            let tile = tile(graph, history).absolute().left(px(left)).top(px(top));
            let tile = tile.id(("pinned", graph as usize));
            match grab.cloned() {
                None => tile,
                Some(grab) => tile
                    .occlude()
                    .cursor(CursorStyle::OpenHand)
                    .border_color(theme::stats_first())
                    .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                        grab(graph, event.position, window, cx);
                    }),
            }
        })
        .collect()
}

fn tile(graph: Graph, history: &History) -> Div {
    let alert = graph == Graph::Lost && history.losses().last() == Some(&true);
    let (icon, chart) = match graph {
        Graph::Ping => ("\u{ec4a}", charts::bare(vec![history.delay()], Vec::new())),
        Graph::Lost => ("\u{e7ba}", charts::ticks(history.losses())),
        Graph::Traffic => ("\u{e8cb}", charts::bare(history.traffic(), Vec::new())),
        Graph::Pictures => ("\u{e714}", charts::bare(vec![history.pictures()], Vec::new())),
    };
    div()
        .w(px(WIDTH))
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
    use gpui_kit::{point, px, size};

    use super::{Corner, Drag, Graph, HEIGHT, Pins, WIDTH};

    #[test]
    fn the_choice_comes_back_as_it_was_saved() {
        let pins = Pins {
            corner: Corner::TopLeft,
            ..Pins::default().toggled(Graph::Lost).toggled(Graph::Pictures)
        };
        // As older versions wrote it.
        assert_eq!(pins.write(), "lost pictures top-left");
        assert_eq!(Pins::read(&pins.write()), pins);
        assert!(!pins.toggled(Graph::Lost).toggled(Graph::Pictures).any());
        let moved = Pins::read("ping lost@2500,10000 bottom-right");
        assert_eq!(moved.write(), "ping lost@2500,10000 bottom-right");
    }

    #[test]
    fn an_unknown_choice_pins_nothing() {
        for text in ["", "clock", "ping,lost", "  ", "clock@1,2"] {
            assert_eq!(Pins::read(text), Pins::default(), "{text}");
        }
        // A place that is none: the corner.
        assert_eq!(Pins::read("ping@here"), Pins::read("ping"));
    }

    #[test]
    fn a_chart_stays_where_it_was_dragged_and_the_others_do_not_move() {
        let window = size(px(1000.), px(700.));
        let at = |pins: Pins, graph: Graph, window: (f32, f32)| {
            let mut places = pins.places(window);
            places.find(|(known, _)| *known == graph).unwrap().1
        };
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.2 && (a.1 - b.1).abs() < 0.2;
        let pins = Pins::read("ping lost bottom-left");
        let (ping, lost) = (
            at(pins, Graph::Ping, (1000., 700.)),
            at(pins, Graph::Lost, (1000., 700.)),
        );
        assert!(ping.1 < lost.1);

        let mouse = point(px(ping.0 + 10.), px(ping.1 + 5.));
        let drag = Drag::start(Graph::Ping, mouse, pins, window).unwrap();
        let moved = drag.moved(point(px(410.), px(205.)), pins, window);
        assert!(near(at(moved, Graph::Ping, (1000., 700.)), (400., 200.)));
        assert!(near(at(moved, Graph::Lost, (1000., 700.)), lost));
        assert_eq!(Pins::read(&moved.write()), moved);

        // Never outside, also in a smaller window.
        let corner = drag.moved(point(px(5000.), px(5000.)), moved, window);
        for (width, height) in [(1000., 700.), (400., 300.), (100., 20.)] {
            let (left, top) = at(corner, Graph::Ping, (width, height));
            assert!(near((left, top), ((width - WIDTH).max(0.), (height - HEIGHT).max(0.))));
        }
        assert!(Drag::start(Graph::Traffic, mouse, pins, window).is_none());
    }
}

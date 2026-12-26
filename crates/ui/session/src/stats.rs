//! "Stats for nerds": what the engine measured in the last minute, over the picture.

use std::{collections::VecDeque, rc::Rc, time::Duration};

use crate::pins::{self, Graph, Pins};
use engine::{Ping, Sample, Traffic};
use gpui_kit::*;
use ui_kit::{
    i18n::{decimal, tr},
    theme,
    widgets::{Handler, checkbox},
};

/// One sample a second.
const HISTORY: usize = 60;
/// Pings without a single answer before we say that the computer does not answer them.
const SILENT_PINGS: usize = 3;
const WIDTH: f32 = 340.;
const CHART: f32 = 44.;

#[derive(Default)]
pub struct History {
    samples: VecDeque<Sample>,
    /// At least once since the measures began: only then a missing answer is a lost packet.
    answered: bool,
}

impl History {
    pub fn push(&mut self, sample: Sample) {
        self.answered |= matches!(sample.ping, Ping::Answer(_));
        if self.samples.len() == HISTORY {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    fn last(&self) -> Option<&Sample> {
        self.samples.back()
    }

    fn ping(&self) -> PingState {
        let sent = self
            .samples
            .iter()
            .filter(|sample| sample.ping != Ping::Unavailable)
            .count();
        if sent == 0 {
            return if self.samples.is_empty() {
                PingState::Waiting
            } else {
                PingState::Unavailable
            };
        }
        if !self.answered {
            return if sent < SILENT_PINGS {
                PingState::Waiting
            } else {
                PingState::Silent
            };
        }
        let times: Vec<f32> = self
            .samples
            .iter()
            .filter_map(|sample| match sample.ping {
                Ping::Answer(time) => Some(time),
                _ => None,
            })
            .collect();
        let lost = self.samples.iter().filter(|sample| sample.ping == Ping::Lost).count();
        PingState::Measured {
            times: Summary::of(&times),
            lost,
            sent,
        }
    }

    /// The pings, or the delay of TCP for a computer that does not answer them.
    pub fn delay(&self) -> Series {
        let values = match self.ping() {
            PingState::Silent | PingState::Unavailable => self.series(tcp_delay),
            _ => self.series(|sample| match sample.ping {
                Ping::Answer(time) => Some(time.into()),
                _ => None,
            }),
        };
        (values, theme::stats_first())
    }

    /// Which seconds lost their packet. Empty while that cannot be told.
    pub fn losses(&self) -> Vec<bool> {
        match self.ping() {
            PingState::Measured { .. } => self.samples.iter().map(|sample| sample.ping == Ping::Lost).collect(),
            _ => Vec::new(),
        }
    }

    /// Received, then sent.
    pub fn traffic(&self) -> Vec<Series> {
        let rate = |value: fn(Traffic) -> f64| self.series(move |sample| sample.traffic.map(value));
        vec![
            (rate(|traffic| traffic.received), theme::stats_first()),
            (rate(|traffic| traffic.sent), theme::stats_second()),
        ]
    }

    pub fn pictures(&self) -> Series {
        (
            self.series(|sample| Some(sample.video.pictures.into())),
            theme::stats_first(),
        )
    }

    fn series(&self, value: impl Fn(&Sample) -> Option<f64>) -> Vec<Option<f64>> {
        self.samples.iter().map(value).collect()
    }
}

fn tcp_delay(sample: &Sample) -> Option<f64> {
    sample.traffic.map(|traffic| f64::from(traffic.round_trip))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum PingState {
    Waiting,
    /// Behind a gateway, or no address.
    Unavailable,
    /// It never answered: a firewall, most of the time. That is no loss.
    Silent,
    Measured {
        /// `None` when a whole minute got lost.
        times: Option<Summary>,
        lost: usize,
        sent: usize,
    },
}

/// In milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Summary {
    last: f32,
    lowest: f32,
    mean: f32,
    highest: f32,
    /// Mean change from one answer to the next.
    jitter: f32,
}

impl Summary {
    fn of(times: &[f32]) -> Option<Self> {
        let last = *times.last()?;
        let changes: f32 = times.windows(2).map(|pair| (pair[1] - pair[0]).abs()).sum();
        Some(Self {
            last,
            lowest: times.iter().copied().fold(f32::INFINITY, f32::min),
            mean: times.iter().sum::<f32>() / times.len() as f32,
            highest: times.iter().copied().fold(0., f32::max),
            jitter: changes / (times.len() - 1).max(1) as f32,
        })
    }
}

/// What the window knows by itself.
#[derive(Clone, Copy, Default)]
pub struct Facts {
    pub desktop: (u32, u32),
    /// As the server measured them.
    pub round_trip: Option<u32>,
    pub bandwidth: Option<u32>,
    pub lasted: Duration,
    pub reconnections: u32,
    /// The user's choice.
    pub udp: bool,
    pub pins: Pins,
}

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// What the user can do in the panel.
pub struct Actions {
    pub close: Click,
    pub set_udp: Handler<bool>,
    pub set_pins: Handler<Pins>,
}

pub fn draw(
    history: &History,
    facts: Facts,
    actions: Actions,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let pin = |graph| pins::button(graph, facts.pins, &actions.set_pins).into_any_element();
    let column = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .p(px(12.))
        .child(header(actions.close))
        .child(ping_block(history, pin(Graph::Ping), pin(Graph::Lost)))
        .child(traffic_block(history, pin(Graph::Traffic)))
        .child(video_block(history, facts, pin(Graph::Pictures)))
        .children(facts.pins.any().then(|| {
            muted(tr(
                "Glissez les graphiques épinglés où vous voulez. Ils y restent une fois ce panneau fermé.",
                "Drag the pinned charts where you want them. They stay there once this panel is closed.",
            ))
        }))
        .child(session_block(history, facts))
        .child(udp_block(facts.udp, actions.set_udp, window, cx));
    div()
        .id("stats")
        // The picture behind gets nothing of the mouse.
        .occlude()
        .absolute()
        .top(px(crate::bar::HEIGHT + 8.))
        .right(px(8.))
        .w(px(WIDTH))
        .max_h(relative(0.93))
        .overflow_y_scroll()
        .rounded(px(8.))
        .border_1()
        .border_color(theme::popup_border())
        .bg(theme::stats_ground())
        .text_color(theme::text())
        // The bar has the same, whatever the style.
        .font_family(ui_kit::fonts::TEXT)
        .text_size(px(12.))
        .line_height(px(16.))
        .child(column)
}

fn header(close: Click) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .child(
            div()
                .flex_1()
                .font_weight(FontWeight::SEMIBOLD)
                .text_size(px(13.))
                .child(tr("Stats pour nerds", "Stats for nerds")),
        )
        .child(muted(tr("60 dernières secondes", "Last 60 seconds")))
        .child(
            div()
                .id("close-stats")
                .ml(px(8.))
                .size(px(20.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .font_family(ui_kit::fonts::SYMBOLS)
                .text_size(px(9.))
                .hover(|style| style.bg(theme::row_hover()))
                .on_click(close)
                .child("\u{e8bb}"),
        )
}

fn ping_block(history: &History, pin: AnyElement, pin_lost: AnyElement) -> Div {
    let title = "Ping";
    let instead = |reason: &'static str, pin| {
        // Windows measures the way to the server on every connection.
        let last = history.last().and_then(tcp_delay);
        let value = last.map_or_else(unavailable, |time| milliseconds(time as f32));
        block(tr("Délai TCP", "TCP delay"), value, pin)
            .child(muted(reason))
            .children(last.map(|_| chart(vec![history.delay()], Vec::new(), milliseconds_f64)))
    };
    let state = history.ping();
    let losses = match state {
        PingState::Measured { lost, sent, .. } => {
            let percent = 100. * lost as f64 / sent as f64;
            format!("{} %  ({lost} {} {sent})", number(percent, 1), tr("sur", "of"))
        }
        PingState::Waiting => "...".into(),
        PingState::Unavailable | PingState::Silent => unavailable(),
    };
    // In every state: its pin may be there from another session.
    let losses = row()
        .child(key(theme::stats_lost()))
        .child(div().flex_1().child(tr("Paquets perdus", "Lost packets")))
        .child(div().font_weight(FontWeight::SEMIBOLD).child(losses))
        .child(pin_lost);
    let ping = match state {
        PingState::Waiting => block(title, "...".into(), pin).child(muted(tr("Mesure en cours...", "Measuring..."))),
        PingState::Unavailable => instead(
            tr(
                "Ping impossible ici (passerelle ou droits du système).",
                "No ping is possible here (gateway or system rights).",
            ),
            pin,
        ),
        PingState::Silent => instead(
            tr(
                "La machine ne répond pas au ping. Pertes non mesurables.",
                "The computer does not answer pings. Losses cannot be measured.",
            ),
            pin,
        ),
        PingState::Measured { times, .. } => {
            let detail = times.map(|times| {
                format!(
                    "min {}  ·  {} {}  ·  max {}  ·  {} {}",
                    number(times.lowest.into(), 1),
                    tr("moy", "avg"),
                    number(times.mean.into(), 1),
                    number(times.highest.into(), 1),
                    tr("gigue", "jitter"),
                    milliseconds(times.jitter),
                )
            });
            let last = match history.last().map(|sample| sample.ping) {
                Some(Ping::Answer(time)) => milliseconds(time),
                _ => tr("perdu", "lost").into(),
            };
            block(title, last, pin).children(detail.map(muted)).child(chart(
                vec![history.delay()],
                history.losses(),
                milliseconds_f64,
            ))
        }
    };
    ping.child(losses)
}

fn traffic_block(history: &History, pin: AnyElement) -> Div {
    let last = history.last().and_then(|sample| sample.traffic);
    let title = tr("Débit TCP", "TCP throughput");
    let Some(Traffic {
        received,
        sent,
        retransmitted,
        round_trip,
    }) = last
    else {
        return block(title, unavailable(), pin);
    };
    let legend = |color: Rgba, label: &'static str, value: f64| {
        row().flex_1().child(key(color)).child(muted(label)).child(bits(value))
    };
    let sent_again = format!(
        "{} {}  ·  {} {}",
        tr("Renvoyé :", "Sent again:"),
        bytes(retransmitted),
        tr("délai", "delay"),
        milliseconds(round_trip)
    );
    block(title, String::new(), pin)
        .child(
            row()
                .child(legend(theme::stats_first(), tr("Reçu", "Received"), received))
                .child(legend(theme::stats_second(), tr("Envoyé", "Sent"), sent)),
        )
        .child(chart(history.traffic(), Vec::new(), bits))
        .child(muted(sent_again))
}

fn video_block(history: &History, facts: Facts, pin: AnyElement) -> Div {
    let title = tr("Images affichées", "Pictures shown");
    let Some(video) = history.last().map(|sample| sample.video) else {
        return block(title, "...".into(), pin);
    };
    let per_second = tr("/s", "/s");
    let delay = video.delay.map_or_else(|| "-".into(), milliseconds);
    let (width, height) = facts.desktop;
    let detail = format!(
        "{width} × {height}  ·  {} {delay}  ·  {} Mpx/s",
        tr("affichage", "drawing"),
        number(video.pixels / 1e6, 1)
    );
    block(title, format!("{}{per_second}", number(video.pictures.into(), 0)), pin)
        .child(muted(detail))
        .child(chart(vec![history.pictures()], Vec::new(), |value| {
            format!("{}/s", number(value, 0))
        }))
}

fn session_block(history: &History, facts: Facts) -> Div {
    let line = |label: &'static str, value: String| {
        row()
            .child(div().flex_1().text_color(theme::disabled_text()).child(label))
            .child(value)
    };
    let transport = match history.last() {
        Some(sample) if sample.udp => "TCP + UDP",
        Some(_) => "TCP",
        None => "...",
    };
    let seconds = facts.lasted.as_secs();
    let lasted = format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60);
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .pt(px(8.))
        .border_t_1()
        .border_color(theme::stats_grid())
        .child(line(tr("Transport", "Transport"), transport.into()))
        .child(line(
            tr("Délai mesuré par le serveur", "Delay measured by the server"),
            facts.round_trip.map_or_else(unavailable, |time| format!("{time} ms")),
        ))
        .child(line(
            tr("Bande passante estimée", "Estimated bandwidth"),
            facts
                .bandwidth
                .map_or_else(unavailable, |kilobits| bits(f64::from(kilobits) * 1000.)),
        ))
        .child(line(tr("Durée", "Duration"), lasted))
        .child(line(
            tr("Reconnexions", "Reconnections"),
            facts.reconnections.to_string(),
        ))
}

fn udp_block(on: bool, set: Handler<bool>, window: &mut Window, cx: &mut App) -> Div {
    let label = tr("Autoriser UDP en plus de TCP", "Allow UDP beside TCP");
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .pt(px(8.))
        .border_t_1()
        .border_color(theme::stats_grid())
        .child(
            div()
                .h(theme::dp(16.))
                .child(checkbox("udp", label, on, true, set, window, cx)),
        )
        .child(muted(tr(
            "Peut réduire les à-coups quand des paquets se perdent (Wi-Fi, VPN). À décocher si la connexion est \
             instable. Compte dès la prochaine connexion.",
            "Can shorten the hitches when packets get lost (Wi-Fi, VPN). Untick it if the connection is unstable. \
             Counts from the next connection on.",
        )))
}

/// `pin`: keeps its chart on the screen.
fn block(title: &'static str, value: String, pin: AnyElement) -> Div {
    div().flex().flex_col().gap(px(3.)).child(
        row()
            .child(div().flex_1().child(title))
            .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(value))
            .child(pin),
    )
}

fn row() -> Div {
    div().flex().items_center().gap(px(6.))
}

fn muted(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(11.))
        .text_color(theme::disabled_text())
        .child(text.into())
}

/// The colour of a line, beside its name.
fn key(color: Rgba) -> Div {
    div().flex_none().size(px(8.)).rounded(px(2.)).bg(color)
}

fn unavailable() -> String {
    tr("non disponible", "not available").into()
}

fn number(value: f64, decimals: usize) -> String {
    decimal(format!("{value:.decimals$}"))
}

fn milliseconds(value: f32) -> String {
    milliseconds_f64(value.into())
}

fn milliseconds_f64(value: f64) -> String {
    format!("{} ms", number(value, usize::from(value < 100.)))
}

fn bits(rate: f64) -> String {
    match rate {
        1e9.. => format!("{} Gbit/s", number(rate / 1e9, 1)),
        1e6.. => format!("{} Mbit/s", number(rate / 1e6, 1)),
        _ => format!("{} kbit/s", number(rate / 1e3, 0)),
    }
}

fn bytes(count: u64) -> String {
    let count = count as f64;
    if count >= 1e6 {
        format!("{} {}", number(count / 1e6, 1), tr("Mo", "MB"))
    } else {
        format!("{} {}", number(count / 1e3, 0), tr("ko", "kB"))
    }
}

/// The next round number, so that the scale does not move with every value.
fn round_up(value: f64) -> f64 {
    let power = 10f64.powf(value.max(1.).log10().floor());
    [1., 1.5, 2., 3., 5., 7.5]
        .into_iter()
        .map(|step| step * power)
        .find(|step| *step >= value)
        .unwrap_or(10. * power)
}

pub type Series = (Vec<Option<f64>>, Rgba);

/// Only the lines, as high as its place.
pub fn bare(series: Vec<Series>, lost: Vec<bool>) -> AnyElement {
    let top = scale(&series);
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| paint(bounds, &series, &lost, top, window),
    )
    .size_full()
    .into_any_element()
}

/// A small mark for every second, a high red one for a lost packet. Nothing while losses cannot be told.
pub fn ticks(lost: Vec<bool>) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let step = bounds.size.width.as_f32() / HISTORY as f32;
            let height = bounds.size.height.as_f32();
            let shown = if lost.is_empty() { 0 } else { HISTORY };
            for index in 0..shown {
                // The newest on the right.
                let is_lost = (index + lost.len())
                    .checked_sub(HISTORY)
                    .is_some_and(|index| lost[index]);
                let (width, height_of, color) = if is_lost {
                    (step.max(3.), height, theme::stats_lost())
                } else {
                    ((step - 1.).max(1.), 4., theme::stats_grid())
                };
                let origin = bounds.origin + point(px(step * index as f32), px(height - height_of));
                window.paint_quad(fill(Bounds::new(origin, size(px(width), px(height_of))), color));
            }
        },
    )
    .size_full()
    .into_any_element()
}

fn scale(series: &[Series]) -> f64 {
    let values = series.iter().flat_map(|(values, _)| values.iter().flatten().copied());
    round_up(values.fold(0., f64::max))
}

/// One scale from zero, the newest on the right. `lost`: the seconds to mark over the whole height.
fn chart(series: Vec<Series>, lost: Vec<bool>, scale_text: fn(f64) -> String) -> Div {
    let top = scale(&series);
    div().relative().w_full().h(px(CHART)).child(bare(series, lost)).child(
        div()
            .absolute()
            .top(px(1.))
            .left(px(2.))
            .text_size(px(9.))
            .line_height(px(11.))
            .text_color(theme::disabled_text())
            // "30,0 ms" says no more than "30 ms".
            .child(scale_text(top).replace(",0 ", " ").replace(".0 ", " ")),
    )
}

fn paint(bounds: Bounds<Pixels>, series: &[Series], lost: &[bool], top: f64, window: &mut Window) {
    let (width, height) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
    // Room for the dot of the last value.
    let step = (width - 5.) / (HISTORY - 1) as f32;
    let x = |index: usize, count: usize| step * (HISTORY - count + index) as f32;
    let y = |value: f64| height - 1. - (height - 5.) * (value / top) as f32;
    let at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));

    for line in [0.5, height / 2., height - 0.5] {
        let place = Bounds::new(at(0., line.floor()), size(bounds.size.width, px(1.)));
        window.paint_quad(fill(place, theme::stats_grid()));
    }
    for (index, _) in lost.iter().enumerate().filter(|(_, lost)| **lost) {
        let place = Bounds::new(at(x(index, lost.len()) - 1.5, 0.), size(px(3.), bounds.size.height));
        window.paint_quad(fill(place, theme::stats_lost()));
    }
    let alone = series.len() == 1;
    for (values, color) in series {
        let points: Vec<Option<(f32, f32)>> = values
            .iter()
            .enumerate()
            .map(|(index, value)| value.map(|value| (x(index, values.len()), y(value))))
            .collect();
        for part in points.split(Option::is_none) {
            let part: Vec<(f32, f32)> = part.iter().flatten().copied().collect();
            let (Some(first), Some(last)) = (part.first(), part.last()) else {
                continue;
            };
            if part.len() < 2 {
                continue;
            }
            if alone {
                let mut area = PathBuilder::fill();
                area.move_to(at(first.0, height - 1.));
                part.iter().for_each(|(x, y)| area.line_to(at(*x, *y)));
                area.line_to(at(last.0, height - 1.));
                area.close();
                if let Ok(area) = area.build() {
                    window.paint_path(area, Rgba { a: 0.16, ..*color });
                }
            }
            let mut line = PathBuilder::stroke(px(2.));
            line.move_to(at(first.0, first.1));
            part[1..].iter().for_each(|(x, y)| line.line_to(at(*x, *y)));
            if let Ok(line) = line.build() {
                window.paint_path(line, *color);
            }
        }
        if let Some(Some((x, y))) = points.last() {
            let dot = |radius: f32| Bounds::new(at(x - radius, y - radius), size(px(2. * radius), px(2. * radius)));
            window.paint_quad(fill(dot(5.), theme::popup()).corner_radii(px(5.)));
            window.paint_quad(fill(dot(3.5), *color).corner_radii(px(3.5)));
        }
    }
}

/// `--demo:stats`: the panel and some charts with a made-up minute, over a made-up desktop.
pub struct Demo {
    history: History,
    facts: Facts,
    open: bool,
    drag: Option<pins::Drag>,
}

impl Demo {
    pub fn new() -> Self {
        let mut history = History::default();
        for second in 0..HISTORY {
            let wave = |period: f64| (second as f64 / period).sin();
            let burst = if (22..34).contains(&second) { 1. } else { 0. };
            let ping = 11.5 + 2.2 * wave(2.3) + 1.1 * wave(0.9) + 9. * burst * wave(1.7).abs();
            history.push(Sample {
                ping: if second == 27 || second == 31 {
                    Ping::Lost
                } else {
                    Ping::Answer(ping as f32)
                },
                traffic: Some(Traffic {
                    received: 9.2e6 + 3.1e6 * wave(5.) + 14e6 * burst,
                    sent: 0.9e6 + 0.3e6 * wave(3.),
                    retransmitted: 18_000,
                    round_trip: 12.1,
                }),
                udp: true,
                video: engine::Video {
                    pictures: (52. + 7. * wave(4.) - 14. * burst) as f32,
                    updates: 60.,
                    pixels: 48e6 + 9e6 * wave(3.),
                    delay: Some(3.4),
                },
            });
        }
        Self {
            history,
            facts: Facts {
                desktop: (1920, 1080),
                round_trip: Some(12),
                bandwidth: Some(94_000),
                lasted: Duration::from_secs(4521),
                reconnections: 0,
                udp: true,
                pins: Pins::read("ping lost traffic bottom-left"),
            },
            open: true,
            drag: None,
        }
    }
}

impl Render for Demo {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = self.open.then(|| {
            let actions = Actions {
                close: Box::new(cx.listener(|demo, _, _, cx| {
                    demo.open = false;
                    cx.notify();
                })),
                set_udp: change(cx, |facts, on| facts.udp = on),
                set_pins: change(cx, |facts, pins| facts.pins = pins),
            };
            draw(&self.history, self.facts, actions, window, cx)
        });
        let this = cx.weak_entity();
        let grab: pins::Grab = Rc::new(move |graph, mouse, window, cx| {
            _ = this.update(cx, |demo, _| {
                demo.drag = pins::Drag::start(graph, mouse, demo.facts.pins, window.viewport_size());
            });
        });
        div()
            .relative()
            .size_full()
            .bg(theme::demo_desktop())
            .on_mouse_move(cx.listener(|demo, event: &MouseMoveEvent, window, cx| {
                if event.pressed_button != Some(MouseButton::Left) {
                    demo.drag = None;
                }
                if let Some(drag) = demo.drag {
                    let pins = drag.moved(event.position, demo.facts.pins, window.viewport_size());
                    demo.facts.pins = pins;
                    cx.notify();
                }
            }))
            .children(panel)
            .children(pins::draw(
                &self.history,
                self.facts.pins,
                window.viewport_size(),
                self.open.then_some(&grab),
            ))
    }
}

fn change<T: 'static>(cx: &Context<Demo>, set: fn(&mut Facts, T)) -> Handler<T> {
    let this = cx.entity();
    Rc::new(move |value, _, cx| {
        this.update(cx, |demo, cx| {
            set(&mut demo.facts, value);
            cx.notify();
        });
    })
}

#[cfg(test)]
mod tests {
    // Not everything: GPUI has a `test` macro of its own.
    use super::{HISTORY, History, Ping, PingState, Sample, Summary, bits, number, round_up};

    fn history(pings: &[Ping]) -> History {
        let mut history = History::default();
        for ping in pings {
            history.push(Sample {
                ping: *ping,
                ..Sample::default()
            });
        }
        history
    }

    #[test]
    fn a_computer_that_never_answers_loses_nothing() {
        assert_eq!(history(&[]).ping(), PingState::Waiting);
        assert_eq!(history(&[Ping::Lost]).ping(), PingState::Waiting);
        assert_eq!(history(&[Ping::Lost; 20]).ping(), PingState::Silent);
        assert!(history(&[Ping::Lost; 20]).losses().is_empty());
        assert_eq!(history(&[Ping::Unavailable; 5]).ping(), PingState::Unavailable);
    }

    #[test]
    fn losses_count_once_it_answered() {
        let pings = [Ping::Answer(10.), Ping::Lost, Ping::Answer(14.), Ping::Answer(12.)];
        let PingState::Measured { times, lost, sent } = history(&pings).ping() else {
            panic!("not measured");
        };
        assert_eq!((lost, sent), (1, 4));
        let expected = Summary {
            last: 12.,
            lowest: 10.,
            mean: 12.,
            highest: 14.,
            jitter: 3.,
        };
        assert_eq!(times, Some(expected));

        // The answer left the minute, but the losses since are real.
        let mut long = history(&[Ping::Answer(10.)]);
        for _ in 0..HISTORY {
            long.push(Sample {
                ping: Ping::Lost,
                ..Sample::default()
            });
        }
        let expected = PingState::Measured {
            times: None,
            lost: HISTORY,
            sent: HISTORY,
        };
        assert_eq!(long.ping(), expected);
    }

    #[test]
    fn numbers_and_scales_are_readable() {
        // The first test of the program chooses the language.
        let expected = ui_kit::i18n::tr("12,3", "12.3");
        assert_eq!(number(12.34, 1), expected);
        assert_eq!(bits(12_340_000.), format!("{expected} Mbit/s"));
        assert_eq!(
            [0., 4., 14., 50., 51., 800.].map(round_up),
            [1., 5., 15., 50., 75., 1000.]
        );
    }
}

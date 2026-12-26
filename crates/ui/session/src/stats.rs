//! "Stats for nerds": what the engine measured in the last minute, over the picture.

use std::{collections::VecDeque, rc::Rc, time::Duration};

use crate::pins::{self, Graph, Pins};
use engine::{Ping, Sample, Traffic};
use gpui_kit::*;
use ui_kit::{
    bar,
    charts::{
        self, Click, HISTORY, Series, Summary, bits, block, bytes, chart, key, milliseconds, milliseconds_f64, muted,
        number, row, unavailable,
    },
    i18n::tr,
    theme,
    widgets::{Handler, checkbox},
};

/// Pings without a single answer before we say that the computer does not answer them.
const SILENT_PINGS: usize = 3;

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
    let pins_hint = facts.pins.any().then(|| {
        muted(tr(
            "Glissez les graphiques épinglés où vous voulez. Ils y restent une fois ce panneau fermé.",
            "Drag the pinned charts where you want them. They stay there once this panel is closed.",
        ))
    });
    let blocks = [
        Some(ping_block(history, pin(Graph::Ping), pin(Graph::Lost))),
        Some(traffic_block(history, pin(Graph::Traffic))),
        Some(video_block(history, facts, pin(Graph::Pictures))),
        pins_hint,
        Some(session_block(history, facts)),
        Some(udp_block(facts.udp, actions.set_udp, window, cx)),
    ];
    let blocks = blocks.into_iter().flatten().map(IntoElement::into_any_element);
    charts::panel(bar::HEIGHT, actions.close, blocks.collect())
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
            let detail = times.map(|times| times.text());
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
    let sent_again = format!(
        "{} {}  ·  {} {}",
        tr("Renvoyé :", "Sent again:"),
        bytes(retransmitted),
        tr("délai", "delay"),
        milliseconds(round_trip)
    );
    block(title, String::new(), pin)
        .child(charts::traffic_legend(received, sent))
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
    let transport = match history.last() {
        Some(sample) if sample.udp => "TCP + UDP",
        Some(_) => "TCP",
        None => "...",
    };
    let round_trip = facts.round_trip.map(|time| format!("{time} ms"));
    let bandwidth = facts.bandwidth.map(|kilobits| bits(f64::from(kilobits) * 1000.));
    charts::facts(vec![
        (tr("Transport", "Transport"), transport.into()),
        (
            tr("Délai mesuré par le serveur", "Delay measured by the server"),
            round_trip.unwrap_or_else(unavailable),
        ),
        (
            tr("Bande passante estimée", "Estimated bandwidth"),
            bandwidth.unwrap_or_else(unavailable),
        ),
        (tr("Durée", "Duration"), charts::duration(facts.lasted)),
        (tr("Reconnexions", "Reconnections"), facts.reconnections.to_string()),
    ])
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
    use super::{HISTORY, History, Ping, PingState, Sample, Summary};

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
}

//! "Stats for nerds" of a terminal: how fast its connection is, in the last minute.

use std::{collections::VecDeque, time::Duration};

use gpui_kit::*;
use ssh::{Measure, Size, Traffic};
use ui_kit::{
    charts::{self, Click, HISTORY, Series, Summary, bits, block, chart, milliseconds, milliseconds_f64, muted},
    i18n::tr,
    theme,
};

#[derive(Default)]
pub struct History(VecDeque<Measure>);

impl History {
    pub fn push(&mut self, measure: Measure) {
        if self.0.len() == HISTORY {
            self.0.pop_front();
        }
        self.0.push_back(measure);
    }

    fn series(&self, value: impl Fn(&Measure) -> Option<f64>, color: Rgba) -> Series {
        (self.0.iter().map(value).collect(), color)
    }
}

/// What the window knows by itself.
pub struct Facts {
    pub size: Size,
    pub lasted: Duration,
    pub reconnections: u32,
}

/// `top`: see [`charts::panel`].
pub fn draw(history: &History, facts: &Facts, top: f32, close: Click) -> impl IntoElement + use<> {
    let lines = charts::facts(vec![
        (tr("Transport", "Transport"), "SSH (TCP)".into()),
        (
            tr("Terminal", "Terminal"),
            format!("{} × {}", facts.size.columns, facts.size.lines),
        ),
        (tr("Durée", "Duration"), charts::duration(facts.lasted)),
        (tr("Reconnexions", "Reconnections"), facts.reconnections.to_string()),
    ]);
    let blocks = [delay_block(history), traffic_block(history), lines];
    charts::panel(
        top,
        close,
        blocks.into_iter().map(IntoElement::into_any_element).collect(),
    )
}

fn delay_block(history: &History) -> Div {
    let title = tr("Délai SSH", "SSH delay");
    let Some(last) = history.0.back() else {
        return block(title, "...".into(), None::<AnyElement>).child(muted(tr("Mesure en cours...", "Measuring...")));
    };
    let times: Vec<f32> = history.0.iter().filter_map(|measure| measure.round_trip).collect();
    let value = last
        .round_trip
        .map_or_else(|| tr("pas de réponse", "no answer").into(), milliseconds);
    let series = history.series(|measure| measure.round_trip.map(f64::from), theme::stats_first());
    block(title, value, None::<AnyElement>)
        .children(Summary::of(&times).map(|times| muted(times.text())))
        .child(chart(vec![series], Vec::new(), milliseconds_f64))
}

fn traffic_block(history: &History) -> Div {
    let title = tr("Débit SSH", "SSH throughput");
    let Some(Traffic { received, sent }) = history.0.back().and_then(|measure| measure.traffic) else {
        return block(title, "...".into(), None::<AnyElement>);
    };
    let rate = |value: fn(Traffic) -> f64, color| history.series(move |measure| measure.traffic.map(value), color);
    let series = vec![
        rate(|traffic| traffic.received, theme::stats_first()),
        rate(|traffic| traffic.sent, theme::stats_second()),
    ];
    block(title, String::new(), None::<AnyElement>)
        .child(charts::traffic_legend(received, sent))
        .child(chart(series, Vec::new(), bits))
}

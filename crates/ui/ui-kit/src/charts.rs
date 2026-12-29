//! What the "stats for nerds" of every kind of session are made of: the panel, its lines, and charts of a minute.

use std::time::Duration;

use gpui_kit::*;

use crate::{
    fonts,
    i18n::{decimal, tr},
    theme,
};

/// Values in a chart: one a second.
pub const HISTORY: usize = 60;
const WIDTH: f32 = 340.;
const CHART: f32 = 44.;

pub type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// "Stats for nerds", on the right of a session. `top`: under what is there already, in logical pixels.
pub fn panel(top: f32, close: Click, blocks: Vec<AnyElement>) -> impl IntoElement {
    div()
        .id("stats")
        // The picture behind gets nothing of the mouse.
        .occlude()
        .absolute()
        .top(px(top + 8.))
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
        .font_family(fonts::TEXT)
        .text_size(px(12.))
        .line_height(px(16.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .p(px(12.))
                .child(header(close))
                .children(blocks),
        )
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
                .font_family(fonts::SYMBOLS)
                .text_size(px(9.))
                .hover(|style| style.bg(theme::row_hover()))
                .on_click(close)
                .child("\u{e8bb}"),
        )
}

/// Received and sent, each in its colour and in bits a second.
pub fn traffic_legend(received: f64, sent: f64) -> Div {
    let legend = |color: Rgba, label: &'static str, value: f64| {
        row().flex_1().child(key(color)).child(muted(label)).child(bits(value))
    };
    row()
        .child(legend(theme::stats_first(), tr("Reçu", "Received"), received))
        .child(legend(theme::stats_second(), tr("Envoyé", "Sent"), sent))
}

/// Facts under the charts.
pub fn facts(lines: Vec<(&'static str, String)>) -> Div {
    let lines = lines.into_iter().map(|(label, value)| {
        row()
            .child(div().flex_1().text_color(theme::disabled_text()).child(label))
            .child(value)
    });
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .pt(px(8.))
        .border_t_1()
        .border_color(theme::stats_grid())
        .children(lines)
}

pub fn duration(lasted: Duration) -> String {
    let seconds = lasted.as_secs();
    format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

/// In milliseconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Summary {
    pub last: f32,
    pub lowest: f32,
    pub mean: f32,
    pub highest: f32,
    /// Mean change from one answer to the next.
    pub jitter: f32,
}

impl Summary {
    pub fn of(times: &[f32]) -> Option<Self> {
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

    pub fn text(&self) -> String {
        format!(
            "min {}  ·  {} {}  ·  max {}  ·  {} {}",
            number(self.lowest.into(), 1),
            tr("moy", "avg"),
            number(self.mean.into(), 1),
            number(self.highest.into(), 1),
            tr("gigue", "jitter"),
            milliseconds(self.jitter),
        )
    }
}

/// `pin`: keeps its chart on the screen.
pub fn block(title: &'static str, value: String, pin: impl Into<Option<AnyElement>>) -> Div {
    div().flex().flex_col().gap(px(3.)).child(
        row()
            .child(div().flex_1().child(title))
            .child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(value))
            .children(pin.into()),
    )
}

pub fn row() -> Div {
    div().flex().items_center().gap(px(6.))
}

pub fn muted(text: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(11.))
        .text_color(theme::disabled_text())
        .child(text.into())
}

/// The colour of a line, beside its name.
pub fn key(color: Rgba) -> Div {
    div().flex_none().size(px(8.)).rounded(px(2.)).bg(color)
}

pub fn unavailable() -> String {
    tr("non disponible", "not available").into()
}

pub fn number(value: f64, decimals: usize) -> String {
    decimal(format!("{value:.decimals$}"))
}

pub fn milliseconds(value: f32) -> String {
    milliseconds_f64(value.into())
}

pub fn milliseconds_f64(value: f64) -> String {
    format!("{} ms", number(value, usize::from(value < 100.)))
}

pub fn bits(rate: f64) -> String {
    match rate {
        1e9.. => format!("{} Gbit/s", number(rate / 1e9, 1)),
        1e6.. => format!("{} Mbit/s", number(rate / 1e6, 1)),
        _ => format!("{} kbit/s", number(rate / 1e3, 0)),
    }
}

pub fn bytes(count: u64) -> String {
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
pub fn chart(series: Vec<Series>, lost: Vec<bool>, scale_text: fn(f64) -> String) -> Div {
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

#[cfg(test)]
mod tests {
    // Not everything: GPUI has a `test` macro of its own.
    use super::{Duration, bits, duration, number, round_up};

    #[test]
    fn numbers_and_scales_are_readable() {
        // The first test of the program chooses the language.
        let expected = crate::i18n::tr("12,3", "12.3");
        assert_eq!(number(12.34, 1), expected);
        assert_eq!(bits(12_340_000.), format!("{expected} Mbit/s"));
        assert_eq!(
            [0., 4., 14., 50., 51., 800.].map(round_up),
            [1., 5., 15., 50., 75., 1000.]
        );
        assert_eq!(duration(Duration::from_secs(3725)), "1:02:05");
    }
}

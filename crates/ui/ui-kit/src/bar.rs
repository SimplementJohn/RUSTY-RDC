//! The connection bar of full screen, the same for a remote desktop and a terminal: when it shows, and how it looks.

use std::time::{Duration, Instant};

use gpui_kit::{prelude::FluentBuilder, *};

use crate::{fonts, i18n::tr, theme, tile::Face, widgets::hint_view};

/// Logical pixels.
pub const WIDTH: f32 = 520.;
pub const HEIGHT: f32 = 28.;
/// How far below the top of the screen it comes off, when the user drags it down.
pub const PULL: i32 = 40;

/// Each side is one wave: it leaves the edge of the screen over `FLARE`, and turns under the bar over `CORNER`. Together
/// they are as high as the bar, so that nothing in between is straight.
const FLARE: f32 = 12.;
const CORNER: f32 = HEIGHT - FLARE;
/// How far the handles of a curve go for a quarter of a circle.
const ROUND: f32 = 0.5523;

const SLIDE: Duration = Duration::from_millis(200);
/// Between the mouse leaving and the bar.
const STAY: Duration = Duration::from_millis(700);

/// Slides away unless pinned, and comes back when the mouse touches the top edge.
pub struct Bar {
    pinned: bool,
    shown: bool,
    /// When `shown` changed.
    since: Option<Instant>,
    /// When to slide away, while the mouse is elsewhere.
    leaves: Option<Instant>,
    /// Its middle, as a part of the window's width.
    place: f32,
    /// While the user drags it: from its middle to the mouse.
    grabbed: Option<f32>,
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            pinned: true,
            shown: true,
            since: None,
            leaves: None,
            place: 0.5,
            grabbed: None,
        }
    }
}

impl Bar {
    pub fn is_pinned(&self) -> bool {
        self.pinned
    }

    /// Unpinned with a click, so the mouse is on it: it stays until the mouse leaves.
    pub fn toggle_pin(&mut self) {
        self.pinned = !self.pinned;
        self.leaves = None;
    }

    fn middle(&self, window_width: f32) -> f32 {
        let half = WIDTH.min(window_width) / 2.;
        (self.place * window_width).clamp(half, window_width - half)
    }

    /// Its left edge.
    pub fn left(&self, window_width: f32) -> f32 {
        self.middle(window_width) - WIDTH.min(window_width) / 2.
    }

    pub fn grab(&mut self, x: f32, window_width: f32) {
        self.grabbed = Some(x - self.middle(window_width));
    }

    pub fn is_grabbed(&self) -> bool {
        self.grabbed.is_some()
    }

    pub fn drag(&mut self, x: f32, window_width: f32) {
        if let Some(grabbed) = self.grabbed {
            self.place = (x - grabbed) / window_width.max(1.);
            // Back from outside, the bar follows at once.
            self.place = self.middle(window_width) / window_width.max(1.);
        }
    }

    pub fn release(&mut self) {
        self.grabbed = None;
    }

    /// The mouse moved to this place, in logical pixels. Returns whether to call [`Self::update`] after a while, given
    /// by [`Self::leaves_in`].
    pub fn mouse_move(&mut self, x: f32, y: f32, window_width: f32, now: Instant) -> bool {
        let over = self.shown && y < HEIGHT && (x - self.middle(window_width)).abs() <= WIDTH / 2.;
        if over || y < 1. {
            self.leaves = None;
            let returns = !self.shown;
            if returns {
                self.show(true, now);
            }
            return returns;
        }
        let leaving = self.shown && !self.pinned && self.leaves.is_none();
        if leaving {
            self.leaves = Some(now + STAY);
        }
        leaving
    }

    pub fn leaves_in(&self, now: Instant) -> Option<Duration> {
        Some(self.leaves?.saturating_duration_since(now))
    }

    pub fn update(&mut self, now: Instant) {
        if self.leaves.is_some_and(|leaves| leaves <= now) {
            self.leaves = None;
            self.show(false, now);
        }
        if self.since.is_some_and(|since| now >= since + SLIDE) {
            self.since = None;
        }
    }

    fn show(&mut self, shown: bool, now: Instant) {
        // From where it is, when it turns back half way.
        let left = self.since.map_or(Duration::ZERO, |since| {
            SLIDE.saturating_sub(now.saturating_duration_since(since))
        });
        self.shown = shown;
        self.since = Some(now.checked_sub(left).unwrap_or(now));
    }

    pub fn is_sliding(&self) -> bool {
        self.since.is_some()
    }

    /// 0: away, 1: in place.
    pub fn position(&self, now: Instant) -> f32 {
        let progress = self.since.map_or(1., |since| {
            (now.saturating_duration_since(since).as_secs_f32() / SLIDE.as_secs_f32()).min(1.)
        });
        if self.shown { progress } else { 1. - progress }
    }
}

/// Lit bars of the signal icon, out of 4, by round trip in milliseconds.
fn quality(round_trip: u32) -> usize {
    match round_trip {
        0..50 => 4,
        50..100 => 3,
        100..200 => 2,
        _ => 1,
    }
}

fn quality_text(round_trip: u32, shortcut: &str) -> String {
    let quality = match quality(round_trip) {
        4 => tr("excellente", "excellent"),
        3 => tr("bonne", "good"),
        2 => tr("moyenne", "fair"),
        _ => tr("faible", "poor"),
    };
    let sentence = tr(
        "La qualité de la connexion à l’ordinateur distant est",
        "The quality of the connection to the remote computer is",
    );
    let delay = tr("Temps aller-retour :", "Round-trip time:");
    let more = tr("Cliquez pour les stats ({}).", "Click for the stats ({}).").replace("{}", shortcut);
    format!("{sentence} {quality}. {delay} {round_trip} ms. {more}")
}

type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

type Press = Box<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>;

pub struct Actions {
    pub pin: Click,
    pub stats: Click,
    /// `None` for a remote desktop.
    pub files: Option<Click>,
    /// The left button went down on the title.
    pub grab: Press,
    /// `None` on a computer with one monitor.
    pub all_monitors: Option<Click>,
    pub minimize: Click,
    pub restore: Click,
    pub close: Click,
}

pub struct Look {
    pub title: SharedString,
    /// Of the saved server.
    pub face: Option<Face>,
    /// `None` before the first measure.
    pub round_trip: Option<u32>,
    /// The keys that open the stats.
    pub stats_keys: &'static str,
    pub pinned: bool,
    /// See [`Bar::position`].
    pub position: f32,
    /// See [`Bar::left`].
    pub left: f32,
    pub on_all_monitors: bool,
}

pub fn draw(look: Look, actions: Actions, window: &Window) -> impl IntoElement + use<> {
    let Look {
        title,
        face,
        round_trip,
        stats_keys,
        pinned,
        position,
        left,
        on_all_monitors,
    } = look;
    let button = |id: &'static str, glyph: &'static str, hint: &'static str, danger: bool, on_click: Click| {
        slot(36.)
            .id(id)
            .items_center()
            // Windows 10 and 11 both have it.
            .font_family(fonts::SYMBOLS)
            .text_size(px(10.))
            .hover(move |style| {
                style.bg(if danger {
                    theme::close_hover()
                } else {
                    theme::bar_hover()
                })
            })
            .active(|style| style.opacity(0.8))
            .tooltip(move |_, cx| hint_view(hint, cx))
            .on_click(on_click)
            .child(glyph)
    };
    let pin = if pinned {
        button(
            "pin",
            "\u{e77a}",
            tr("Détacher la barre", "Unpin the bar"),
            false,
            actions.pin,
        )
    } else {
        button(
            "pin",
            "\u{e718}",
            tr("Épingler la barre", "Pin the bar"),
            false,
            actions.pin,
        )
    };
    div()
        .absolute()
        .top(px((position - 1.) * HEIGHT))
        .left(px(left))
        .max_w_full()
        .child(ground())
        .child(
            div()
                .id("connection-bar")
                // The picture behind gets nothing of the mouse.
                .occlude()
                .w(px(WIDTH))
                .max_w_full()
                .h(px(HEIGHT))
                .flex()
                .items_center()
                .overflow_hidden()
                .px(px(6.))
                .text_color(theme::on_bar())
                .font_family(fonts::TEXT)
                .text_size(px(12.))
                .child(pin)
                .children(
                    actions
                        .all_monitors
                        .map(|on_click| monitors_button(on_all_monitors, on_click)),
                )
                .children(round_trip.map(|round_trip| signal(round_trip, stats_keys, actions.stats)))
                .children(face.map(|face| div().flex_none().ml(px(6.)).child(face.tile(18., window))))
                .child(
                    div()
                        .h_full()
                        .line_height(px(HEIGHT))
                        .on_mouse_down(MouseButton::Left, actions.grab)
                        .flex_1()
                        .min_w_0()
                        .px(px(8.))
                        .text_center()
                        .truncate()
                        .child(title),
                )
                .children(actions.files.map(|on_click| {
                    let hint = tr("Fichiers (Ctrl+Maj+E)", "Files (Ctrl+Shift+E)");
                    button("files", "\u{f12b}", hint, false, on_click)
                }))
                .child(button(
                    "minimize",
                    "\u{e921}",
                    tr("Réduire", "Minimize"),
                    false,
                    actions.minimize,
                ))
                .child(button(
                    "restore",
                    "\u{e923}",
                    tr("Niveau inférieur", "Restore Down"),
                    false,
                    actions.restore,
                ))
                .child(button("close", "\u{e8bb}", tr("Fermer", "Close"), true, actions.close)),
        )
}

/// Where a button is, with its light under the mouse.
fn slot(width: f32) -> Div {
    div()
        .flex_none()
        .flex()
        .justify_center()
        .h(px(HEIGHT - 6.))
        .w(px(width - 2.))
        .mx(px(1.))
        .rounded(px(8.))
}

/// It hangs from the edge of the screen: a wave on each side, and round below.
fn ground() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            let outline = |mut path: PathBuilder, inset: f32| {
                let (width, height) = (bounds.size.width.as_f32(), bounds.size.height.as_f32() - inset);
                let at = |x: f32, y: f32| bounds.origin + point(px(x), px(y));
                let (left, right) = (FLARE + inset, width - FLARE - inset);
                let (flare, corner) = (FLARE * (1. - ROUND), CORNER * (1. - ROUND));
                let below = height - FLARE;
                path.move_to(at(inset, 0.));
                path.cubic_bezier_to(at(left, FLARE), at(left - flare, 0.), at(left, flare));
                path.cubic_bezier_to(
                    at(left + CORNER, height),
                    at(left, FLARE + below * ROUND),
                    at(left + corner, height),
                );
                path.line_to(at(right - CORNER, height));
                path.cubic_bezier_to(
                    at(right, FLARE),
                    at(right - corner, height),
                    at(right, FLARE + below * ROUND),
                );
                path.cubic_bezier_to(at(width - inset, 0.), at(right, flare), at(right + flare, 0.));
                path
            };
            let mut ground = outline(PathBuilder::fill(), 0.);
            ground.close();
            if let Ok(ground) = ground.build() {
                window.paint_path(ground, theme::bar_ground());
            }
            for (color, inset) in theme::bar_edges().into_iter().zip([0.5, 1.5]) {
                if let Ok(edge) = outline(PathBuilder::stroke(px(1.)), inset).build() {
                    window.paint_path(edge, color);
                }
            }
        },
    )
    .absolute()
    .top_0()
    .left(px(-FLARE))
    .right(px(-FLARE))
    .h(px(HEIGHT))
}

/// Two screens, one over the other. Filled while the session is on all of them.
fn monitors_button(on: bool, on_click: Click) -> impl IntoElement {
    let screen = || {
        div()
            .absolute()
            .w(px(12.))
            .h(px(9.))
            .rounded(px(1.))
            .border_1()
            .border_color(theme::on_bar())
            .when(on, |screen| screen.bg(theme::on_bar()))
    };
    let hint = if on {
        tr("N’utiliser que cet écran", "Use this monitor only")
    } else {
        tr("Utiliser tous les écrans", "Use all monitors")
    };
    slot(36.)
        .id("all-monitors")
        .items_center()
        .when(on, |button| button.bg(theme::bar_hover()))
        .hover(|style| style.bg(theme::bar_hover()))
        .active(|style| style.opacity(0.8))
        .tooltip(move |_, cx| hint_view(hint, cx))
        .on_click(on_click)
        .child(
            div()
                .relative()
                .w(px(18.))
                .h(px(16.))
                .child(screen().top_0().left_0().when(on, |screen| screen.opacity(0.55)))
                .child(screen().top(px(4.)).left(px(5.)).border_color(theme::on_bar()))
                // Its foot.
                .child(
                    div()
                        .absolute()
                        .top(px(14.))
                        .left(px(8.))
                        .w(px(6.))
                        .h(px(1.))
                        .bg(theme::on_bar()),
                ),
        )
}

fn signal(round_trip: u32, stats_keys: &'static str, on_click: Click) -> impl IntoElement {
    let lit = quality(round_trip);
    slot(28.)
        .id("signal")
        .pb(px(5.))
        .items_end()
        .gap(px(1.))
        .children((0..4).map(|index| {
            div()
                .w(px(3.))
                .h(px(3. + 3. * index as f32))
                .bg(theme::on_bar())
                .when(index >= lit, |bar| bar.opacity(0.35))
        }))
        .hover(|style| style.bg(theme::bar_hover()))
        .on_click(on_click)
        .tooltip(move |_, cx| hint_view(quality_text(round_trip, stats_keys), cx))
}

#[cfg(test)]
mod tests {
    // Not everything: GPUI has a `test` macro of its own.
    use super::{Bar, Duration, Instant, SLIDE, STAY, WIDTH, quality};

    const WINDOW: f32 = 1920.;
    const MIDDLE: f32 = WINDOW / 2.;

    fn after(start: Instant, milliseconds: u64) -> Instant {
        start + Duration::from_millis(milliseconds)
    }

    /// Unpinned, and slid away.
    fn away(start: Instant) -> Bar {
        let mut bar = Bar::default();
        bar.toggle_pin();
        assert!(bar.mouse_move(MIDDLE, 500., WINDOW, start));
        bar.update(after(start, 700));
        bar.update(after(start, 900));
        bar
    }

    #[test]
    fn a_pinned_bar_stays() {
        let start = Instant::now();
        let mut bar = Bar::default();
        assert!(!bar.mouse_move(MIDDLE, 500., WINDOW, start));
        bar.update(after(start, 5000));
        assert_eq!(bar.position(after(start, 5000)), 1.);
    }

    #[test]
    fn an_unpinned_bar_leaves_after_the_mouse_and_returns_at_the_edge() {
        let start = Instant::now();
        let mut bar = Bar::default();
        bar.toggle_pin();
        assert!(!bar.mouse_move(MIDDLE, 10., WINDOW, start), "the mouse is still on it");
        assert!(bar.mouse_move(MIDDLE, 500., WINDOW, start));
        assert_eq!(bar.leaves_in(start), Some(STAY));
        // The time does not start again with each move.
        assert!(!bar.mouse_move(MIDDLE, 501., WINDOW, after(start, 300)));
        bar.update(after(start, 700));
        assert_eq!(bar.position(after(start, 800)), 0.5);
        assert!(bar.is_sliding());
        bar.update(after(start, 900));
        assert!(!bar.is_sliding());
        assert_eq!(bar.position(after(start, 900)), 0.);

        // Where it was is the remote desktop's now.
        assert!(!bar.mouse_move(MIDDLE, 10., WINDOW, after(start, 1000)));
        assert!(bar.mouse_move(5., 0., WINDOW, after(start, 1000)));
        bar.update(after(start, 1200));
        assert_eq!(bar.position(after(start, 1200)), 1.);
    }

    #[test]
    fn coming_back_in_time_keeps_it() {
        let start = Instant::now();
        let mut bar = Bar::default();
        bar.toggle_pin();
        bar.mouse_move(MIDDLE, 500., WINDOW, start);
        bar.mouse_move(MIDDLE, 5., WINDOW, after(start, 400));
        bar.update(after(start, 800));
        assert_eq!(bar.position(after(start, 800)), 1.);
    }

    #[test]
    fn it_turns_back_from_where_it_is() {
        let start = Instant::now();
        let mut bar = away(start);
        let back = after(start, 1000);
        bar.mouse_move(MIDDLE, 0., WINDOW, back);
        bar.mouse_move(MIDDLE, 500., WINDOW, back);
        // Pushed away again when a quarter of the way is left.
        bar.show(false, back + SLIDE * 3 / 4);
        let position = bar.position(back + SLIDE * 3 / 4);
        assert!((position - 0.75).abs() < 0.01, "{position}");
    }

    #[test]
    fn it_follows_the_mouse_and_stays_in_the_window() {
        let mut bar = Bar::default();
        assert_eq!(bar.left(WINDOW), MIDDLE - WIDTH / 2.);
        bar.drag(300., WINDOW);
        assert_eq!(bar.left(WINDOW), MIDDLE - WIDTH / 2., "nobody holds it");
        bar.grab(MIDDLE + 20., WINDOW);
        bar.drag(MIDDLE + 120., WINDOW);
        assert_eq!(bar.left(WINDOW).round(), MIDDLE - WIDTH / 2. + 100.);
        bar.drag(9000., WINDOW);
        assert_eq!(bar.left(WINDOW).round(), WINDOW - WIDTH);
        bar.drag(-9000., WINDOW);
        assert_eq!(bar.left(WINDOW).round(), 0.);
        bar.release();
        assert!(!bar.is_grabbed());

        // The mouse is on it where it is now, not in the middle.
        bar.toggle_pin();
        assert!(!bar.mouse_move(10., 5., WINDOW, Instant::now()));
        assert!(bar.mouse_move(MIDDLE, 5., WINDOW, Instant::now()), "it may leave");
        assert_eq!(bar.left(300.), 0., "a window smaller than the bar");
    }

    #[test]
    fn slower_is_worse() {
        assert_eq!([10, 60, 150, 900].map(quality), [4, 3, 2, 1]);
    }
}

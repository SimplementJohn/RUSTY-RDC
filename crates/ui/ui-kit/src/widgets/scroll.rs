//! A framed list that scrolls, with a bar that shows where it is. The bar also serves what draws itself.

use std::rc::Rc;

use gpui_kit::*;

use super::Handler;
use crate::theme;

/// The classic width of the bar. The content stays out of it.
const BAR: f32 = 15.;
/// The classic length of the shortest thumb.
const SHORTEST: f32 = 20.;
/// The classic step of an arrow.
const STEP: f32 = 40.;

/// From the top of the thumb to the mouse, while the user holds it.
#[derive(Default)]
struct Drag(Option<Pixels>);

/// Lengths along the bar.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Thumb {
    top: f32,
    length: f32,
}

impl Thumb {
    /// `None` when everything is in view. `hidden`: how much of the content is not. `scrolled`: how much is above.
    fn new(track: f32, view: f32, hidden: f32, scrolled: f32, shortest: f32) -> Option<Self> {
        if hidden < 1. || track <= shortest {
            return None;
        }
        let length = (track * view / (view + hidden)).clamp(shortest, track);
        let top = (track - length) * (scrolled / hidden).clamp(0., 1.);
        Some(Self { top, length })
    }

    /// How much of the content is above when the thumb is there.
    fn scrolled(self, top: f32, track: f32, hidden: f32) -> f32 {
        (top / (track - self.length).max(1.)).clamp(0., 1.) * hidden
    }
}

/// The caller gives it a height, and keeps `handle` between two frames.
pub fn scroll_list(
    id: impl Into<ElementId>,
    handle: &ScrollHandle,
    content: impl IntoIterator<Item = AnyElement>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let id = id.into();
    let drag = window.use_keyed_state(id.clone(), cx, |_, _| Drag::default());
    div()
        .relative()
        .w_full()
        .overflow_hidden()
        .rounded(theme::list_radius())
        .border_1()
        .border_color(theme::control_border())
        .bg(theme::list())
        .child(
            div()
                .id(id)
                .size_full()
                .p(theme::dp(4.))
                .pr(theme::dp(BAR + 4.))
                .overflow_y_scroll()
                .track_scroll(handle)
                .children(content),
        )
        .child({
            let handle = handle.clone();
            let place = {
                let handle = handle.clone();
                move || Scrolled {
                    view: handle.bounds().size.height,
                    hidden: handle.max_offset().y.abs(),
                    above: -handle.offset().y,
                }
            };
            let go = move |above: Pixels, window: &mut Window, _: &mut App| {
                handle.set_offset(point(handle.offset().x, -above));
                window.refresh();
            };
            bar(place, Rc::new(go), drag)
        })
}

/// What of a content is in view.
#[derive(Clone, Copy, Debug)]
pub struct Scrolled {
    pub view: Pixels,
    /// All that is not in view.
    pub hidden: Pixels,
    /// The part of it above the view.
    pub above: Pixels,
}

/// A bar alone, at the right of its `relative()` parent. `go` gets how much must be above.
pub fn scroll_bar(
    id: impl Into<ElementId>,
    scrolled: Scrolled,
    go: Handler<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let drag = window.use_keyed_state(id, cx, |_, _| Drag::default());
    bar(move || scrolled, go, drag).into_any_element()
}

/// The room it takes.
pub fn scroll_bar_width() -> Pixels {
    theme::dp(BAR)
}

fn bar(place: impl Fn() -> Scrolled + 'static, go: Handler<Pixels>, drag: Entity<Drag>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            // The arrows of the original style are squares.
            let end = if theme::has_scroll_arrows() {
                bounds.size.width
            } else {
                px(0.)
            };
            let track = Bounds::new(
                bounds.origin + point(px(0.), end),
                size(bounds.size.width, bounds.size.height - end * 2.),
            );
            // Only known once the content has its place.
            let Scrolled { view, hidden, above } = place();
            let length = f32::from(track.size.height);
            let Some(thumb) = Thumb::new(
                length,
                view.into(),
                hidden.into(),
                above.into(),
                theme::dp(SHORTEST).into(),
            ) else {
                return;
            };
            let place = Bounds::new(
                track.origin + point(px(0.), px(thumb.top)),
                size(track.size.width, px(thumb.length)),
            );
            let lit = drag.read(cx).0.is_some() || place.contains(&window.mouse_position());
            paint(bounds, place, lit, window);

            let go = move |scrolled: f32, window: &mut Window, cx: &mut App| {
                go(px(scrolled.clamp(0., hidden.into())), window, cx);
            };
            let now = thumb.scrolled(thumb.top, length, hidden.into());
            let (press, pressed) = (go.clone(), drag.clone());
            window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                let mouse = event.position;
                if phase != DispatchPhase::Bubble || event.button != MouseButton::Left || !bounds.contains(&mouse) {
                    return;
                }
                cx.stop_propagation();
                if place.contains(&mouse) {
                    return pressed.update(cx, |drag, _| drag.0 = Some(mouse.y - place.top()));
                }
                // An arrow, or a page towards the mouse.
                let step = if track.contains(&mouse) {
                    f32::from(view) * 0.9
                } else {
                    theme::dp(STEP).into()
                };
                press(if mouse.y < place.top() { now - step } else { now + step }, window, cx);
            });
            let mut was_lit = lit;
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let Some(grabbed) = drag.read(cx).0 else {
                    let lit = place.contains(&event.position);
                    if std::mem::replace(&mut was_lit, lit) != lit {
                        window.refresh();
                    }
                    return;
                };
                // The button may have been released outside the window.
                if event.pressed_button == Some(MouseButton::Left) {
                    let top = f32::from(event.position.y - grabbed - track.top());
                    go(thumb.scrolled(top, length, hidden.into()), window, cx);
                } else {
                    drag.update(cx, |drag, _| drag.0 = None);
                    window.refresh();
                }
            });
        },
    )
    .absolute()
    .top_0()
    .bottom_0()
    .right_0()
    .w(theme::dp(BAR))
}

fn paint(bounds: Bounds<Pixels>, place: Bounds<Pixels>, lit: bool, window: &mut Window) {
    let color = if lit {
        theme::scroll_thumb_lit()
    } else {
        theme::scroll_thumb()
    };
    if !theme::has_scroll_arrows() {
        // Thin and round, in the middle.
        let width = theme::dp(if lit { 7. } else { 5. });
        let thumb = Bounds::new(
            point(place.center().x - width / 2., place.top() + theme::dp(3.)),
            size(width, place.size.height - theme::dp(6.)),
        );
        window.paint_quad(fill(thumb, color).corner_radii(width / 2.));
        return;
    }
    window.paint_quad(fill(bounds, theme::scroll_track()));
    window.paint_quad(fill(place, color));
    let side = bounds.size.width;
    let (width, height) = (theme::dp(3.5), theme::dp(2.));
    for (middle, up) in [(bounds.top() + side / 2., true), (bounds.bottom() - side / 2., false)] {
        let x = bounds.center().x;
        let (base, tip) = if up { (height, -height) } else { (-height, height) };
        let mut arrow = PathBuilder::fill();
        arrow.move_to(point(x - width, middle + base));
        arrow.line_to(point(x, middle + tip));
        arrow.line_to(point(x + width, middle + base));
        arrow.close();
        if let Ok(arrow) = arrow.build() {
            window.paint_path(arrow, theme::arrow());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Thumb;

    #[test]
    fn the_thumb_is_the_part_in_view() {
        assert_eq!(Thumb::new(100., 100., 0., 0., 20.), None, "everything is in view");
        let half = Thumb::new(100., 100., 100., 50., 20.).unwrap();
        assert_eq!((half.top, half.length), (25., 50.));
        assert_eq!(half.scrolled(25., 100., 100.), 50., "and back");
        let long = Thumb::new(100., 100., 9900., 9900., 20.).unwrap();
        assert_eq!((long.top, long.length), (80., 20.), "long enough to be held");
        assert_eq!(long.scrolled(-30., 100., 9900.), 0.);
        assert_eq!(long.scrolled(300., 100., 9900.), 9900.);
        assert_eq!(Thumb::new(10., 100., 50., 0., 20.), None, "no room");
    }
}

use gpui_kit::{prelude::FluentBuilder, *};

use super::{
    Handler,
    focus::{focus_rectangle, use_focus},
};
use crate::{
    keys::{self, Role},
    theme,
};

/// From the edge of the control to the middle of the thumb at the first position.
const INSET: f32 = 13.;

#[derive(Default)]
struct Drag {
    active: bool,
}

/// A trackbar with one tick per position, `0..=max`. In the Rusty style it is filled up to the thumb instead.
pub fn slider(
    id: impl Into<ElementId>,
    max: usize,
    value: usize,
    enabled: bool,
    on_change: Handler<usize>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = id.into();
    let value = value.min(max);
    let (focus, ring) = use_focus(&id, enabled, window, cx);
    keys::register(&focus, Role::Plain, None, window, cx);
    let drag = window.use_keyed_state(id.clone(), cx, |_, _| Drag::default());

    let dragged = on_change.clone();
    div()
        .id(id)
        .track_focus(&focus)
        .relative()
        .w_full()
        .h(theme::dp(31.))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    paint(bounds, max, value, enabled, window);
                    if !enabled {
                        return;
                    }
                    let pressed = {
                        let (drag, on_change) = (drag.clone(), dragged.clone());
                        move |event: &MouseDownEvent, phase: DispatchPhase, window: &mut Window, cx: &mut App| {
                            if phase == DispatchPhase::Bubble
                                && event.button == MouseButton::Left
                                && bounds.contains(&event.position)
                            {
                                drag.update(cx, |drag, _| drag.active = true);
                                report(bounds, max, value, event.position.x, &on_change, window, cx);
                            }
                        }
                    };
                    window.on_mouse_event(pressed);
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture || !drag.read(cx).active {
                            return;
                        }
                        // The button may have been released outside the window.
                        if event.pressed_button == Some(MouseButton::Left) {
                            report(bounds, max, value, event.position.x, &dragged, window, cx);
                        } else {
                            drag.update(cx, |drag, _| drag.active = false);
                        }
                    });
                },
            )
            .size_full(),
        )
        .children(ring.then(focus_rectangle))
        .when(enabled, |this| {
            this.on_key_down(move |event, window, cx| {
                let page = (max / 5).max(1);
                let target = match event.keystroke.key.as_str() {
                    "left" | "up" => value.saturating_sub(1),
                    "right" | "down" => value + 1,
                    "pageup" => value.saturating_sub(page),
                    "pagedown" => value + page,
                    "home" => 0,
                    "end" => max,
                    _ => return,
                }
                .min(max);
                cx.stop_propagation();
                if target != value {
                    on_change(target, window, cx);
                }
            })
        })
        .into_any_element()
}

fn report(
    bounds: Bounds<Pixels>,
    max: usize,
    value: usize,
    x: Pixels,
    on_change: &Handler<usize>,
    window: &mut Window,
    cx: &mut App,
) {
    let position = position_at(classic(x - bounds.left()), classic(bounds.size.width), max);
    if position != value {
        on_change(position, window, cx);
    }
}

/// A length on screen, in the classic layout this file computes with.
fn classic(length: Pixels) -> f32 {
    f32::from(length) / theme::scale()
}

/// The position nearest to `x`, both from the left of the control.
fn position_at(x: f32, width: f32, max: usize) -> usize {
    let step = (width - 1. - 2. * INSET) / max.max(1) as f32;
    // A float below zero becomes 0.
    (((x - INSET) / step).round() as usize).min(max)
}

fn paint(bounds: Bounds<Pixels>, max: usize, value: usize, enabled: bool, window: &mut Window) {
    let at = |x: f32, y: f32, width: f32, height: f32| {
        Bounds::new(
            bounds.origin + point(theme::dp(x), theme::dp(y)),
            size(theme::dp(width), theme::dp(height)),
        )
    };
    let width = classic(bounds.size.width);
    let step = (width - 1. - 2. * INSET) / max.max(1) as f32;
    let middle = |position: usize| (INSET + step * position as f32).round();

    window.paint_quad(quad(
        at(8., 8., width - 16., 4.),
        if theme::is_rusty() { theme::dp(2.) } else { px(0.) },
        theme::track(),
        px(1.),
        theme::track_border(),
        BorderStyle::Solid,
    ));
    if theme::is_rusty() && enabled {
        let done = at(8., 8., middle(value) - 8., 4.);
        window.paint_quad(fill(done, theme::accent()).corner_radii(theme::dp(2.)));
    }
    // Rusty Files has no ticks.
    let ticks = if theme::is_rusty() { 0 } else { max + 1 };
    for position in 0..ticks {
        let height = if position == 0 || position == max { 4. } else { 3. };
        window.paint_quad(fill(at(middle(position), 22., 1., height), theme::tick()));
    }

    // The thumb points at its tick.
    let color = if enabled {
        theme::accent()
    } else {
        theme::disabled_thumb()
    };
    if theme::is_rusty() {
        let knob = |inset: f32, color: Rgba| {
            let side = 14. - 2. * inset;
            let place = at(middle(value) - 6.5 + inset, 3. + inset, side, side);
            fill(place, color).corner_radii(theme::dp(side / 2.))
        };
        window.paint_quad(knob(-0.5, theme::popup_border()));
        window.paint_quad(knob(0., theme::popup()));
        window.paint_quad(knob(3., color));
        return;
    }
    let left = middle(value) - 5.;
    window.paint_quad(fill(at(left, 2., 11., 14.), color));
    let mut tip = PathBuilder::fill();
    tip.move_to(at(left, 16., 0., 0.).origin);
    tip.line_to(at(left + 11., 16., 0., 0.).origin);
    tip.line_to(at(left + 5.5, 21.5, 0., 0.).origin);
    tip.close();
    if let Ok(tip) = tip.build() {
        window.paint_path(tip, color);
    }
}

#[cfg(test)]
mod tests {
    use super::position_at;

    #[test]
    fn mouse_position_snaps_to_the_nearest_tick() {
        assert_eq!(position_at(-40., 126., 10), 0);
        assert_eq!(position_at(13., 126., 10), 0);
        assert_eq!(position_at(37., 126., 10), 2);
        assert_eq!(position_at(500., 126., 10), 10);
        assert_eq!(position_at(60., 126., 0), 0);
    }
}

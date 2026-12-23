use gpui_kit::*;

use crate::theme;

/// The focus of a stateless widget, kept from one render to the next.
struct FocusState {
    handle: FocusHandle,
    focused: bool,
    from_keyboard: bool,
}

/// The handle to track, and whether to draw the focus rectangle.
pub fn use_focus(id: &ElementId, enabled: bool, window: &mut Window, cx: &mut App) -> (FocusHandle, bool) {
    let state = window.use_keyed_state(id.clone(), cx, |_, cx| FocusState {
        handle: cx.focus_handle(),
        focused: false,
        from_keyboard: false,
    });
    state.update(cx, |state, _| {
        let focused = state.handle.is_focused(window);
        // Once shown, the rectangle stays until the focus leaves, whatever the mouse does.
        state.from_keyboard = focused && (window.last_input_was_keyboard() || (state.focused && state.from_keyboard));
        state.focused = focused;
        (state.handle.clone().tab_stop(enabled), state.from_keyboard)
    })
}

/// The dotted rectangle, or the ring of the modern style, over the whole parent. The parent must be `relative()`.
pub fn focus_rectangle() -> AnyElement {
    if theme::is_modern() {
        return div()
            .absolute()
            .inset_0()
            .rounded(theme::radius(0.))
            .border_1()
            .border_color(theme::text())
            .into_any_element();
    }
    canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            let dot = |x: f32, y: f32| {
                fill(
                    Bounds::new(bounds.origin + point(px(x), px(y)), size(px(1.), px(1.))),
                    theme::text(),
                )
            };
            let (width, height) = (
                f32::from(bounds.size.width).round(),
                f32::from(bounds.size.height).round(),
            );
            let mut x = 0.;
            while x < width {
                window.paint_quad(dot(x, 0.));
                window.paint_quad(dot(x, height - 1.));
                x += 2.;
            }
            let mut y = 2.;
            while y < height - 1. {
                window.paint_quad(dot(0., y));
                window.paint_quad(dot(width - 1., y));
                y += 2.;
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

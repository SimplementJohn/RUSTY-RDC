use std::rc::Rc;

use gpui_kit::{prelude::FluentBuilder, *};

use super::{
    Handler,
    focus::{focus_rectangle, use_focus},
    labels::{access_key, caption},
};
use crate::{
    keys::{self, Role},
    text::{Line, parse_label},
    theme,
};

const MIN_WIDTH: f32 = 75.;

/// The width a button needs to show `label` on one line.
pub fn button_width(label: &str, window: &Window) -> Pixels {
    let (text, _) = parse_label(label);
    // The border and a little air on each side, and never less than the smallest button.
    (Line::new(&text, window).width() + theme::dp(12.)).max(theme::dp(MIN_WIDTH))
}

/// A push button. `default`: accent border, and Enter triggers it from anywhere in the window.
pub fn button(
    id: impl Into<ElementId>,
    label: &str,
    default: bool,
    enabled: bool,
    on_click: Handler<()>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = id.into();
    let (focus, ring) = use_focus(&id, enabled, window, cx);
    let trigger = {
        let on_click = on_click.clone();
        Rc::new(move |window: &mut Window, cx: &mut App| on_click((), window, cx))
    };
    let role = if default && enabled && !focus.is_focused(window) {
        Role::Default(trigger.clone())
    } else {
        Role::KeepsEnter
    };
    let access = access_key(label).filter(|_| enabled).map(|key| (key, trigger as Rc<_>));
    keys::register(&focus, role, access, window, cx);

    let group = SharedString::from(format!("button-{id}"));
    let (background, border, shade) = if !enabled {
        (
            theme::disabled_control(),
            theme::disabled_border(),
            theme::disabled_border(),
        )
    } else if default {
        (theme::control(), theme::focus_border(), theme::default_edge())
    } else {
        (theme::control(), theme::control_border(), theme::control_edge())
    };
    div()
        .id(id)
        .group(group.clone())
        .track_focus(&focus)
        .relative()
        .size_full()
        .min_w(theme::dp(MIN_WIDTH))
        .min_h(theme::dp(23.))
        // The Windows theme leaves one pixel around the drawn button.
        .p(theme::dp(1.))
        .child(
            div()
                .id("face")
                .relative()
                .size_full()
                .min_h(theme::dp(21.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::dp(4.))
                .border_1()
                .border_color(border)
                .bg(background)
                .when(enabled, |face| {
                    face.group_hover(group.clone(), |style| {
                        style.bg(theme::button_hover()).border_color(theme::focus_border())
                    })
                    .group_active(group, |style| {
                        style
                            .bg(theme::button_pressed())
                            .border_color(theme::button_pressed_border())
                    })
                })
                .child(caption(label, enabled, window, cx).align(TextAlign::Center))
                // The darker edge under the button.
                .child(
                    div()
                        .absolute()
                        .left(theme::dp(3.))
                        .right(theme::dp(3.))
                        .bottom(theme::dp(-1.))
                        .h(theme::dp(1.))
                        .bg(shade),
                )
                .children(ring.then(|| div().absolute().inset(theme::dp(1.)).child(focus_rectangle()))),
        )
        .when(enabled, |this| {
            this.on_click(move |_, window, cx| on_click((), window, cx))
        })
        .into_any_element()
}

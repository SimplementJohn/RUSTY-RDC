use std::rc::Rc;

use gpui_kit::{prelude::FluentBuilder, *};

use super::{
    Handler,
    focus::{focus_rectangle, use_focus},
    labels::access_key,
};
use crate::{
    keys::{self, Role},
    text::{Paragraph, parse_label},
    theme,
};

/// The round arrow that shows or hides more options. It points up when `expanded`. Unlike other widgets, its access
/// key is always underlined, as in mstsc.
pub fn disclosure(
    id: impl Into<ElementId>,
    label: &str,
    expanded: bool,
    enabled: bool,
    on_click: Handler<()>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = id.into();
    let (focus, ring) = use_focus(&id, enabled, window, cx);
    let action = {
        let on_click = on_click.clone();
        Rc::new(move |window: &mut Window, cx: &mut App| on_click((), window, cx))
    };
    let access = access_key(label).filter(|_| enabled).map(|key| (key, action as Rc<_>));
    keys::register(&focus, Role::KeepsEnter, access, window, cx);

    let (text, underlined) = parse_label(label);
    let color = if enabled { theme::text() } else { theme::disabled_text() };
    let half = |from: Rgba, to: Rgba| {
        div().w_full().h_1_2().bg(linear_gradient(
            180.,
            linear_color_stop(from, 0.),
            linear_color_stop(to, 1.),
        ))
    };
    let arrow = canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            // Base and tip of the triangle.
            let (base, tip) = if expanded { (10., 6.) } else { (6.5, 10.5) };
            let mut arrow = PathBuilder::fill();
            arrow.move_to(bounds.origin + point(theme::dp(5.), theme::dp(base)));
            arrow.line_to(bounds.origin + point(theme::dp(12.), theme::dp(base)));
            arrow.line_to(bounds.origin + point(theme::dp(8.5), theme::dp(tip)));
            arrow.close();
            if let Ok(arrow) = arrow.build() {
                window.paint_path(arrow, theme::round_arrow());
            }
        },
    );
    div()
        .id(id)
        .track_focus(&focus)
        .relative()
        .flex()
        .items_center()
        .child(
            div()
                .relative()
                .flex_none()
                .size(theme::dp(17.))
                .rounded_full()
                .overflow_hidden()
                .border_1()
                .border_color(theme::round_border())
                .bg(theme::round_face())
                .child(
                    div()
                        .absolute()
                        .inset(theme::dp(1.))
                        .rounded_full()
                        .overflow_hidden()
                        .child(half(theme::round_top(), theme::round_above_middle()))
                        .child(half(theme::round_below_middle(), theme::round_bottom())),
                )
                .child(arrow.absolute().inset(theme::dp(-1.))),
        )
        .child(
            div()
                .relative()
                .ml(theme::dp(6.))
                .child(Paragraph::new(text, color).underlined(underlined))
                .children(ring.then(|| div().absolute().inset(theme::dp(-1.)).child(focus_rectangle()))),
        )
        .when(enabled, |this| {
            this.on_click(move |_, window, cx| on_click((), window, cx))
        })
        .into_any_element()
}

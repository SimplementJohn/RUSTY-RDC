use std::rc::Rc;

use gpui_kit::{prelude::FluentBuilder, *};

use super::{
    Handler,
    focus::{focus_rectangle, use_focus},
    labels::{access_key, caption},
};
use crate::{
    keys::{self, Action, Role},
    theme,
};

const MARK: f32 = 13.;

pub fn checkbox(
    id: impl Into<ElementId>,
    label: &str,
    checked: bool,
    enabled: bool,
    on_change: Handler<bool>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let tick = checked.then(|| {
        canvas(
            |_, _, _| (),
            |bounds, (), window, _| {
                let mut tick = PathBuilder::stroke(theme::dp(1.));
                tick.move_to(bounds.origin + point(theme::dp(3.5), theme::dp(6.5)));
                tick.line_to(bounds.origin + point(theme::dp(5.5), theme::dp(8.5)));
                tick.line_to(bounds.origin + point(theme::dp(9.5), theme::dp(4.5)));
                if let Ok(tick) = tick.build() {
                    window.paint_path(tick, theme::on_accent());
                }
            },
        )
        .size_full()
        .into_any_element()
    });
    let mark = mark(checked, enabled).rounded(theme::dp(3.)).children(tick);
    toggle(
        id.into(),
        mark,
        label,
        enabled,
        Rc::new(move |window, cx| on_change(!checked, window, cx)),
        window,
        cx,
    )
}

pub fn radio(
    id: impl Into<ElementId>,
    label: &str,
    selected: bool,
    enabled: bool,
    on_select: Handler<()>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let dot = selected.then(|| {
        div()
            .absolute()
            .inset(theme::dp(4.))
            .rounded_full()
            .bg(theme::on_accent())
    });
    let mark = mark(selected, enabled).rounded_full().children(dot);
    toggle(
        id.into(),
        mark,
        label,
        enabled,
        Rc::new(move |window, cx| on_select((), window, cx)),
        window,
        cx,
    )
}

fn mark(on: bool, enabled: bool) -> Div {
    let (background, border) = match (on, enabled) {
        (true, true) => (theme::accent(), None),
        (true, false) => (theme::disabled_mark_border(), None),
        (false, true) => (theme::mark(), Some(theme::mark_border())),
        (false, false) => (theme::disabled_mark(), Some(theme::disabled_mark_border())),
    };
    div()
        .relative()
        .flex_none()
        .size(theme::dp(MARK))
        .bg(background)
        .when_some(border, |mark, border| mark.border_1().border_color(border))
}

fn toggle(
    id: ElementId,
    mark: Div,
    label: &str,
    enabled: bool,
    action: Action,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let (focus, ring) = use_focus(&id, enabled, window, cx);
    let access = access_key(label).filter(|_| enabled).map(|key| {
        let (focus, action) = (focus.clone(), action.clone());
        let action: Action = Rc::new(move |window, cx| {
            focus.focus(window, cx);
            action(window, cx);
        });
        (key, action)
    });
    keys::register(&focus, Role::Plain, access, window, cx);

    div()
        .id(id)
        .track_focus(&focus)
        .size_full()
        .flex()
        .items_center()
        .child(
            // The mark stays beside the first line of a longer label.
            div().flex().items_start().child(mark).child(
                div()
                    .relative()
                    .min_w_0()
                    .ml(theme::dp(3.))
                    .child(caption(label, enabled, window, cx))
                    .children(ring.then(|| div().absolute().inset(theme::dp(-1.)).child(focus_rectangle()))),
            ),
        )
        .when(enabled, |this| this.on_click(move |_, window, cx| action(window, cx)))
        .into_any_element()
}

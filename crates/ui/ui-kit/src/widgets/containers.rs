use std::rc::Rc;

use gpui_kit::*;

use super::{
    Handler,
    focus::{focus_rectangle, use_focus},
};
use crate::{
    keys::{self, Role},
    text::{Line, Paragraph},
    theme,
};

/// The title breaks the top border, as in a Win32 group box. The content starts at the top left corner of the box,
/// title included: it must leave room for it.
pub fn group_box(title: &str, content: impl IntoElement) -> AnyElement {
    if theme::is_rusty() {
        return card(title, content);
    }
    let line = || div().mt(theme::dp(6.)).h(px(1.)).bg(theme::border());
    div()
        .relative()
        .size_full()
        .child(
            div()
                .absolute()
                .top(theme::dp(6.) + px(1.))
                .left_0()
                .right_0()
                // Windows draws the box one pixel short of its control.
                .bottom(theme::dp(1.))
                .border_1()
                .border_t_0()
                .border_color(theme::border()),
        )
        // The page can be translucent: the title stands in a gap of the border, not over it.
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .flex()
                .items_start()
                .child(line().flex_none().w(theme::dp(7.)))
                .child(
                    div()
                        .flex_none()
                        .px(theme::dp(2.))
                        .child(Paragraph::new(title.to_owned(), theme::text())),
                )
                .child(line().flex_1()),
        )
        .child(content)
        .into_any_element()
}

/// The group box of the Rusty style, with the same place for its content.
fn card(title: &str, content: impl IntoElement) -> AnyElement {
    div()
        .relative()
        .size_full()
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom(theme::dp(1.))
                .rounded(px(8.))
                .border_1()
                .border_color(theme::border())
                .bg(theme::card()),
        )
        .child(
            div()
                .absolute()
                .top(theme::dp(1.))
                .left(theme::dp(10.))
                .child(Paragraph::new(title.to_owned(), theme::disabled_text())),
        )
        .child(content)
        .into_any_element()
}

/// The tab strip and the page under it. Ctrl+Tab and Left/Right switch. The titles come closer to each other when they
/// do not fit in `width`.
#[expect(clippy::too_many_arguments)]
pub fn tabs(
    id: impl Into<ElementId>,
    titles: Vec<SharedString>,
    selected: usize,
    width: Pixels,
    page: impl IntoElement,
    on_change: Handler<usize>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = id.into();
    let (focus, ring) = use_focus(&id, true, window, cx);
    let edge = theme::tab_border();
    let count = titles.len().max(1);
    let switch = {
        let on_change = on_change.clone();
        Rc::new(move |forward: bool, window: &mut Window, cx: &mut App| {
            let step = if forward { 1 } else { count - 1 };
            on_change((selected + step) % count, window, cx);
        })
    };
    keys::register(&focus, Role::Tabs(switch), None, window, cx);

    let text: Pixels = titles.iter().map(|title| Line::new(title, window).width()).sum();
    let around = |wanted: Pixels| wanted.min((width - text) / count as f32).max(px(0.));
    if theme::is_rusty() {
        let around = around(px(16.));
        return rusty_tabs(id, &titles, (selected, around), page, on_change, (focus, ring), window);
    }
    // The strip begins two pixels from the edge, and the last tab ends there.
    let around = around(theme::dp(12.));

    // Windows places the tabs side by side, from the third pixel, and leaves six pixels around the titles.
    let last = titles.len().saturating_sub(1);
    let mut left = theme::dp(2.);
    let mut tabs = Vec::with_capacity(titles.len());
    let mut selected_tab = None;
    for (index, title) in titles.iter().enumerate() {
        let width = Line::new(title, window).width() + around;
        let title = Paragraph::new(title.clone(), theme::text());
        let tab = div().absolute().border_t_1().border_r_1().border_color(edge);
        if index == selected {
            // Two pixels larger on each side, and open on the page.
            let tab = tab
                .top_0()
                .left(left - theme::dp(2.))
                .w(width + theme::dp(4.))
                .h(theme::dp(21.))
                .border_l_1()
                .bg(theme::page());
            let title = div()
                .absolute()
                .top(theme::dp(2.))
                .left(around / 2. + theme::dp(1.))
                .child(title);
            let ring = ring.then(|| div().absolute().inset(theme::dp(2.)).child(focus_rectangle()));
            selected_tab = Some(tab.child(title).children(ring));
        } else {
            let on_change = on_change.clone();
            let width = if index == last { width - theme::dp(2.) } else { width };
            let first_edge = if index == 0 { 1. } else { 0. };
            tabs.push(
                tab.id((id.clone(), index.to_string()))
                    .top(theme::dp(2.))
                    .left(left)
                    .w(width)
                    .h(theme::dp(18.))
                    .border_l(theme::dp(first_edge))
                    .bg(theme::tab())
                    .child(
                        div()
                            .absolute()
                            .top(theme::dp(2.))
                            .left(around / 2. - theme::dp(first_edge))
                            .child(title),
                    )
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        let before = window.focused(cx);
                        on_change(index, window, cx);
                        // The page took the focus: the strip must not take it back.
                        if window.focused(cx) != before {
                            window.prevent_default();
                        }
                    }),
            );
        }
        left += width;
    }

    let frame = || {
        div()
            .absolute()
            .top(theme::dp(20.))
            .left_0()
            .right_0()
            .bottom_0()
            .border_1()
    };
    let strip = div()
        .track_focus(&focus)
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(theme::dp(21.))
        .on_key_down(move |event, window, cx| {
            let Some(next) = next_tab(&event.keystroke.key, selected, count) else {
                return;
            };
            cx.stop_propagation();
            if next < count && next != selected {
                on_change(next, window, cx);
            }
        })
        .children(tabs)
        .children(selected_tab);
    // The page is painted under the strip but comes after it with Tab.
    div()
        .relative()
        .size_full()
        .child(frame().border_color(edge).bg(theme::page()))
        .child(strip)
        .child(frame().border_color(transparent_black()).child(page))
        .into_any_element()
}

fn rusty_tabs(
    id: ElementId,
    titles: &[SharedString],
    (selected, around): (usize, Pixels),
    page: impl IntoElement,
    on_change: Handler<usize>,
    (focus, ring): (FocusHandle, bool),
    window: &Window,
) -> AnyElement {
    let count = titles.len().max(1);
    let change = on_change.clone();
    let tabs = titles.iter().enumerate().map(|(index, title)| {
        let on_change = on_change.clone();
        let on = index == selected;
        let color = if on { theme::text() } else { theme::disabled_text() };
        let width = Line::new(title, window).width();
        let bar = div()
            .absolute()
            .bottom_0()
            .left((width + around - px(18.)) / 2.)
            .w(px(18.))
            .h(px(3.))
            .rounded_full()
            .bg(theme::accent());
        div()
            .id((id.clone(), index.to_string()))
            .relative()
            .flex_none()
            .w(width + around)
            .h(theme::dp(20.))
            .pt(px(3.))
            .px(around / 2.)
            .rounded(theme::radius(0.))
            .hover(|style| style.bg(theme::row_hover()))
            .child(Paragraph::new(title.clone(), color))
            .children(on.then_some(bar))
            .children((on && ring).then(focus_rectangle))
            .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                let before = window.focused(cx);
                on_change(index, window, cx);
                // The page took the focus: the strip must not take it back.
                if window.focused(cx) != before {
                    window.prevent_default();
                }
            })
    });
    let strip = div()
        .track_focus(&focus)
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .flex()
        .on_key_down(move |event, window, cx| {
            let Some(next) = next_tab(&event.keystroke.key, selected, count) else {
                return;
            };
            cx.stop_propagation();
            if next < count && next != selected {
                change(next, window, cx);
            }
        })
        .children(tabs);
    div()
        .relative()
        .size_full()
        .child(strip)
        .child(
            div()
                .absolute()
                .top(theme::dp(20.))
                .left_0()
                .right_0()
                .bottom_0()
                .child(page),
        )
        .into_any_element()
}

/// The tab a key leads to, past the last one at the end. `None`: not a key of the tabs.
fn next_tab(key: &str, selected: usize, count: usize) -> Option<usize> {
    match key {
        "left" | "up" => Some(selected.saturating_sub(1)),
        "right" | "down" => Some(selected + 1),
        "home" => Some(0),
        "end" => Some(count - 1),
        _ => None,
    }
}

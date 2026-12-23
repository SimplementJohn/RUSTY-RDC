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
    div()
        .relative()
        .size_full()
        .child(
            div()
                .absolute()
                .top(px(6.))
                .left_0()
                .right_0()
                // Windows draws the box one pixel short of its control.
                .bottom(px(1.))
                .border_1()
                .border_color(theme::border()),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left(px(7.))
                .px(px(2.))
                .bg(theme::page())
                .child(Paragraph::new(title.to_owned(), theme::text())),
        )
        .child(content)
        .into_any_element()
}

/// The tab strip and the page under it. Ctrl+Tab and Left/Right switch.
pub fn tabs(
    id: impl Into<ElementId>,
    titles: Vec<SharedString>,
    selected: usize,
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

    // Windows places the tabs side by side, from the third pixel, and leaves six pixels around the titles.
    let last = titles.len().saturating_sub(1);
    let mut left = px(2.);
    let mut tabs = Vec::with_capacity(titles.len());
    let mut selected_tab = None;
    for (index, title) in titles.iter().enumerate() {
        let width = Line::new(title, window).width() + px(12.);
        let title = Paragraph::new(title.clone(), theme::text());
        let tab = div().absolute().border_t_1().border_r_1().border_color(edge);
        if index == selected {
            // Two pixels larger on each side, and open on the page.
            let tab = tab
                .top_0()
                .left(left - px(2.))
                .w(width + px(4.))
                .h(px(21.))
                .border_l_1()
                .bg(theme::page());
            let title = div().absolute().top(px(2.)).left(px(7.)).child(title);
            let ring = ring.then(|| div().absolute().inset(px(2.)).child(focus_rectangle()));
            selected_tab = Some(tab.child(title).children(ring));
        } else {
            let on_change = on_change.clone();
            let width = if index == last { width - px(2.) } else { width };
            let first_edge = if index == 0 { 1. } else { 0. };
            tabs.push(
                tab.id((id.clone(), index.to_string()))
                    .top(px(2.))
                    .left(left)
                    .w(width)
                    .h(px(18.))
                    .border_l(px(first_edge))
                    .bg(theme::tab())
                    .child(div().absolute().top(px(2.)).left(px(6. - first_edge)).child(title))
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| on_change(index, window, cx)),
            );
        }
        left += width;
    }

    let frame = || div().absolute().top(px(20.)).left_0().right_0().bottom_0().border_1();
    let strip = div()
        .track_focus(&focus)
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .h(px(21.))
        .on_key_down(move |event, window, cx| {
            let next = match event.keystroke.key.as_str() {
                "left" | "up" => selected.checked_sub(1),
                "right" | "down" => Some(selected + 1).filter(|next| *next < count),
                "home" => Some(0),
                "end" => Some(count - 1),
                _ => return,
            };
            cx.stop_propagation();
            if let Some(next) = next.filter(|next| *next != selected) {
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

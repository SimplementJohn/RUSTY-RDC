use std::rc::Rc;

use gpui_kit::{prelude::FluentBuilder, *};

use super::{
    Handler,
    focus::{focus_rectangle, use_focus},
    popup::{Popup, chevron, popup},
};
use crate::{
    keys::{self, Role},
    text::Paragraph,
    theme,
};

#[derive(Default)]
struct ListState {
    /// The highlighted row, while the list is open.
    open: Option<usize>,
    bounds: Bounds<Pixels>,
    scroll: ScrollHandle,
}

/// A closed list. Up/Down change the value, Alt+Down or F4 opens it.
pub fn dropdown(
    id: impl Into<ElementId>,
    options: Vec<SharedString>,
    selected: usize,
    enabled: bool,
    on_change: Handler<usize>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = id.into();
    let (focus, ring) = use_focus(&id, enabled, window, cx);
    let state = window.use_keyed_state(id.clone(), cx, |_, _| ListState::default());
    if !(enabled && focus.is_focused(window)) {
        state.update(cx, |state, _| state.open = None);
    }
    let (open, bounds, scroll) = {
        let state = state.read(cx);
        (state.open, state.bounds, state.scroll.clone())
    };
    let role = if open.is_some() { Role::KeepsEnter } else { Role::Plain };
    keys::register(&focus, role, None, window, cx);

    let pick: Handler<usize> = {
        let state = state.clone();
        Rc::new(move |index, window, cx| {
            state.update(cx, |state, cx| {
                state.open = None;
                cx.notify();
            });
            if index != selected {
                on_change(index, window, cx);
            }
        })
    };
    let set_open = {
        let state = state.clone();
        move |open: Option<usize>, cx: &mut App| {
            state.update(cx, |state, cx| {
                state.open = open;
                if let Some(row) = open {
                    state.scroll.scroll_to_item(row);
                }
                cx.notify();
            });
        }
    };

    let list = open.map(|highlighted| {
        let close = set_open.clone();
        popup(
            Popup {
                id: ElementId::from((id.clone(), "list")),
                options: &options,
                highlighted: Some(highlighted),
                owner: bounds,
                scroll: &scroll,
                on_pick: pick.clone(),
                on_dismiss: Rc::new(move |(), _, cx| close(None, cx)),
            },
            window,
        )
    });
    let value = options.get(selected).cloned().unwrap_or_default();
    let color = if enabled { theme::text() } else { theme::disabled_text() };
    let toggle = set_open.clone();
    div()
        .id(id)
        .track_focus(&focus)
        .relative()
        .w_full()
        .h(theme::dp(21.))
        .flex()
        .items_center()
        .rounded(theme::dp(3.))
        .border_1()
        .border_color(if enabled {
            theme::list_border()
        } else {
            theme::disabled_border()
        })
        .bg(if enabled {
            theme::control()
        } else {
            theme::disabled_control()
        })
        .when(enabled, |this| this.hover(|style| style.bg(theme::list_hover())))
        .child(
            canvas(
                move |bounds, _, cx| state.update(cx, |state, _| state.bounds = bounds),
                |_, _, _, _| (),
            )
            .absolute()
            .inset(theme::dp(-1.)),
        )
        .child(
            div()
                .absolute()
                .left(theme::dp(if theme::is_rusty() { 8. } else { 3. }))
                .right(theme::dp(20.))
                .h(theme::line_height())
                .overflow_hidden()
                .child(div().w(theme::dp(2000.)).child(Paragraph::new(value, color))),
        )
        .child(chevron(enabled))
        // The darker edge under the list.
        .child(
            div()
                .absolute()
                .left(theme::dp(2.))
                .right(theme::dp(2.))
                .bottom(theme::dp(-1.))
                .h(theme::dp(1.))
                .when(enabled, |edge| edge.bg(theme::list_edge())),
        )
        .children((ring && open.is_none()).then(|| {
            div()
                .absolute()
                .top(theme::dp(2.))
                .bottom(theme::dp(2.))
                .left(theme::dp(2.))
                .right(theme::dp(19.))
                .child(focus_rectangle())
        }))
        .when(enabled, |this| {
            this.on_mouse_down(MouseButton::Left, move |_, _, cx| {
                toggle(if open.is_some() { None } else { Some(selected) }, cx);
            })
            .on_key_down(move |event, window, cx| {
                let count = options.len();
                let key = event.keystroke.key.as_str();
                let current = open.unwrap_or(selected);
                let alt = event.keystroke.modifiers.alt;
                let target = match key {
                    "f4" => {
                        set_open(if open.is_some() { None } else { Some(selected) }, cx);
                        None
                    }
                    "up" | "down" if alt => {
                        match open {
                            Some(row) => pick(row, window, cx),
                            None => set_open(Some(selected), cx),
                        }
                        None
                    }
                    "enter" => match open {
                        Some(row) => {
                            pick(row, window, cx);
                            None
                        }
                        None => return,
                    },
                    "escape" if open.is_some() => {
                        set_open(None, cx);
                        None
                    }
                    "up" | "left" => current.checked_sub(1),
                    "down" | "right" => Some(current + 1),
                    "home" => Some(0),
                    "end" => count.checked_sub(1),
                    // A letter goes to the next option that starts with it.
                    letter if letter.chars().count() == 1 && !event.keystroke.modifiers.modified() => (1..=count)
                        .map(|step| (current + step) % count)
                        .find(|&index| options[index].to_lowercase().starts_with(letter)),
                    _ => return,
                };
                cx.stop_propagation();
                let Some(target) = target.filter(|target| *target < count && *target != current) else {
                    return;
                };
                if open.is_some() {
                    set_open(Some(target), cx);
                } else {
                    pick(target, window, cx);
                }
            })
        })
        .children(list)
        .into_any_element()
}

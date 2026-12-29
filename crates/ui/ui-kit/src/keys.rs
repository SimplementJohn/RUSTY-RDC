//! Keys that work wherever the focus is in a window: Tab, access keys (Alt+letter), Enter for the default button and
//! Ctrl+Tab. The widgets of a window register themselves each time they are rendered.

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

use gpui_kit::*;

use crate::widgets::Handler;

pub type Action = Rc<dyn Fn(&mut Window, &mut App)>;

/// What a widget does with the keys of the whole window.
#[derive(Clone)]
pub enum Role {
    Plain,
    /// Enter belongs to it while it has the focus: a button, or an open list.
    KeepsEnter,
    /// Enter triggers it, unless the focused widget keeps it.
    Default(Action),
    /// Ctrl+Tab switches it, forward or back.
    Tabs(Handler<bool>),
    /// Every key belongs to it while it has the focus: a terminal.
    KeepsAll,
}

type Access = Option<(char, Action)>;

struct Target {
    focus: WeakFocusHandle,
    role: Role,
    access: Access,
}

#[derive(Default)]
struct Keys {
    windows: RefCell<HashMap<WindowId, Vec<Target>>>,
    /// Windows that show the access keys: from the first use of Alt, as in Windows.
    cues: RefCell<HashSet<WindowId>>,
}

impl Global for Keys {}

/// Call it at each render of a widget that owns `focus`. `access` is the access key and what it does.
pub fn register(focus: &FocusHandle, role: Role, access: Option<(char, Action)>, window: &Window, cx: &mut App) {
    if !cx.has_global::<Keys>() {
        cx.set_global(Keys::default());
        cx.intercept_keystrokes(|event, window, cx| {
            if handle(&event.keystroke, window, cx) {
                cx.stop_propagation();
            }
        })
        .detach();
    }
    let mut windows = cx.global::<Keys>().windows.borrow_mut();
    // A window opens rarely: the time to forget those that are gone.
    let window_id = window.window_handle().window_id();
    if !windows.contains_key(&window_id) {
        windows.retain(|_, targets| targets.iter().any(|target| target.focus.upgrade().is_some()));
    }
    let targets = windows.entry(window_id).or_default();
    targets.retain(|target| target.focus.upgrade().is_some_and(|other| other != *focus));
    targets.push(Target {
        focus: focus.downgrade(),
        role,
        access: access.map(|(key, action)| (key.to_lowercase().next().unwrap_or(key), action)),
    });
}

/// Call it at each render: while `focus` has the keyboard, no key does anything else in its window.
pub fn keep_all(focus: &FocusHandle, window: &Window, cx: &mut App) {
    register(focus, Role::KeepsAll, None, window, cx);
}

pub fn cues_visible(window: &Window, cx: &App) -> bool {
    cx.try_global::<Keys>()
        .is_some_and(|keys| keys.cues.borrow().contains(&window.window_handle().window_id()))
}

/// Returns whether the key was used.
fn handle(keystroke: &Keystroke, window: &mut Window, cx: &mut App) -> bool {
    let window_id = window.window_handle().window_id();
    let modifiers = keystroke.modifiers;
    let keys = cx.global::<Keys>();
    let mut targets: Vec<(FocusHandle, Role, Access)> = Vec::new();
    if let Some(registered) = keys.windows.borrow().get(&window_id) {
        // Widgets of a tab that is no longer shown are still in the list.
        targets.extend(registered.iter().filter_map(|target| {
            let focus = target.focus.upgrade().filter(|focus| focus.is_rendered(window))?;
            Some((focus, target.role.clone(), target.access.clone()))
        }));
    }
    if targets.is_empty() {
        return false;
    }
    let focused = targets.iter().position(|(focus, ..)| focus.is_focused(window));
    if focused.is_some_and(|index| matches!(targets[index].1, Role::KeepsAll)) {
        return false;
    }

    match keystroke.key.as_str() {
        "tab" if modifiers.control && !modifiers.alt => {
            let Some(switch) = targets.iter().find_map(|(_, role, _)| match role {
                Role::Tabs(switch) => Some(switch.clone()),
                _ => None,
            }) else {
                return false;
            };
            switch(!modifiers.shift, window, cx);
            true
        }
        "tab" if !modifiers.alt => {
            if modifiers.shift {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            true
        }
        "enter" if !modifiers.modified() => {
            if focused.is_some_and(|index| !matches!(targets[index].1, Role::Plain | Role::Tabs(_))) {
                return false;
            }
            let Some(default) = targets.iter().find_map(|(_, role, _)| match role {
                Role::Default(action) => Some(action.clone()),
                _ => None,
            }) else {
                return false;
            };
            default(window, cx);
            true
        }
        "alt" => {
            if keys.cues.borrow_mut().insert(window_id) {
                window.refresh();
            }
            false
        }
        key if modifiers.alt && !modifiers.control => {
            if keys.cues.borrow_mut().insert(window_id) {
                window.refresh();
            }
            let mut letters = key.chars();
            let (Some(letter), None) = (letters.next(), letters.next()) else {
                return false;
            };
            let matching: Vec<usize> = (0..targets.len())
                .filter(|&index| targets[index].2.as_ref().is_some_and(|(access, _)| *access == letter))
                .collect();
            match matching[..] {
                [] => return false,
                [only] => {
                    if let Some((_, action)) = &targets[only].2 {
                        action(window, cx);
                    }
                }
                // Several widgets share the letter: it only moves the focus from one to the next.
                _ => {
                    let next = matching
                        .iter()
                        .find(|&&index| Some(index) > focused)
                        .unwrap_or(&matching[0]);
                    targets[*next].0.focus(window, cx);
                }
            }
            true
        }
        _ => false,
    }
}

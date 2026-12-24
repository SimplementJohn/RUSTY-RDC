use gpui_kit::*;

use super::focus::{focus_rectangle, use_focus};
use crate::keys::{self, Role};

/// The base of a control with a look of its own: Tab reaches it, and Space or Enter do what `on_click` does. It is
/// `relative()`, and draws the focus rectangle over its content.
pub fn pressable(
    id: impl Into<ElementId>,
    content: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let id = id.into();
    let (focus, ring) = use_focus(&id, true, window, cx);
    keys::register(&focus, Role::KeepsEnter, None, window, cx);
    div()
        .id(id)
        .relative()
        .track_focus(&focus)
        .child(content)
        .children(ring.then(focus_rectangle))
}

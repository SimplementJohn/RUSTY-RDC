use std::rc::Rc;

use gpui_kit::*;

use super::{
    Handler,
    focus::{focus_rectangle, use_focus},
};
use crate::{
    keys::{self, Role},
    text::{Paragraph, file_kinds, parse_label},
    theme,
};

/// The text of a widget, without its `&`.
pub fn caption(label: &str, enabled: bool, window: &Window, cx: &App) -> Paragraph {
    let (text, access) = parse_label(label);
    let color = if enabled { theme::text() } else { theme::disabled_text() };
    Paragraph::new(text, color).underlined(access.filter(|_| keys::cues_visible(window, cx)))
}

pub fn access_key(label: &str) -> Option<char> {
    let (text, access) = parse_label(label);
    text[access?..].chars().next()
}

/// Plain text with the font and widths of mstsc; it wraps.
pub fn text(content: impl Into<SharedString>, color: impl Into<Hsla>) -> impl IntoElement {
    Paragraph::new(content, color)
}

/// Text that wraps, with `.rdp` and `.rrdp` in bold.
pub fn text_about_files(content: impl Into<SharedString>, color: impl Into<Hsla>) -> impl IntoElement {
    let content = content.into();
    let kinds = file_kinds(&content);
    Paragraph::new(content, color).bold(kinds)
}

/// The caption of the next widget: its access key moves the focus there.
pub fn label(content: &str, enabled: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let caption = caption(content, enabled, window, cx);
    let Some(access) = access_key(content) else {
        return caption.into_any_element();
    };
    let id = ElementId::from(SharedString::from(content.to_owned()));
    let (focus, _) = use_focus(&id, false, window, cx);
    let action = {
        let focus = focus.clone();
        Rc::new(move |window: &mut Window, cx: &mut App| {
            focus.focus(window, cx);
            window.focus_next(cx);
        })
    };
    keys::register(&focus, Role::Plain, Some((access, action)), window, cx);
    div().track_focus(&focus).child(caption).into_any_element()
}

/// Running text where the parts in `[brackets]` are links, numbered from 0.
pub fn text_with_links(
    id: impl Into<ElementId>,
    text: &str,
    on_click: Handler<usize>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = id.into();
    let (plain, links) = split_links(text);
    let mut paragraph = Paragraph::new(plain, theme::text());
    for (index, range) in links.into_iter().enumerate() {
        let id = ElementId::from((id.clone(), index.to_string()));
        let (focus, ring) = use_focus(&id, true, window, cx);
        keys::register(&focus, Role::KeepsEnter, None, window, cx);
        let on_click = on_click.clone();
        let area = Box::new(move |size: Size<Pixels>| {
            div()
                .id(id)
                .track_focus(&focus)
                .relative()
                .w(size.width)
                .h(size.height)
                .cursor_pointer()
                .on_click(move |_, window, cx| on_click(index, window, cx))
                .children(ring.then(focus_rectangle))
                .into_any_element()
        });
        paragraph = paragraph.link(range, area);
    }
    paragraph.into_any_element()
}

/// The text without brackets, and where the links are in it.
fn split_links(text: &str) -> (String, Vec<std::ops::Range<usize>>) {
    let mut plain = String::with_capacity(text.len());
    let mut links = Vec::new();
    let mut open = None;
    for character in text.chars() {
        match (character, open) {
            ('[', None) => open = Some(plain.len()),
            (']', Some(start)) => {
                links.push(start..plain.len());
                open = None;
            }
            // A link stays on one line.
            (' ', Some(_)) => plain.push('\u{a0}'),
            _ => plain.push(character),
        }
    }
    (plain, links)
}

#[cfg(test)]
mod tests {
    use super::split_links;

    #[test]
    fn links_are_the_bracketed_parts() {
        let (text, links) = split_links("Vous pouvez les [modifier] ou les [supprimer].");
        assert_eq!(text, "Vous pouvez les modifier ou les supprimer.");
        assert_eq!(
            links.iter().map(|link| &text[link.clone()]).collect::<Vec<_>>(),
            ["modifier", "supprimer"]
        );
    }

    #[test]
    fn a_link_does_not_wrap() {
        let (text, links) = split_links("avec [un lien]");
        assert_eq!(&text[links[0].clone()], "un\u{a0}lien");
    }
}

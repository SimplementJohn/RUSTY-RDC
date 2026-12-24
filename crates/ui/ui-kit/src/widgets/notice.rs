use gpui_kit::*;

use super::{Handler, pressable};
use crate::{
    text::{Line, Paragraph},
    theme,
};

/// A strip across the window: one line of text, and what can be done about it. The first action stands out.
pub fn notice(
    text: impl Into<SharedString>,
    actions: Vec<(SharedString, Handler<()>)>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let actions: Vec<_> = actions
        .into_iter()
        .enumerate()
        .map(|(index, (caption, on_click))| {
            let main = index == 0;
            let color = if main {
                theme::on_notice_button()
            } else {
                theme::on_notice()
            };
            let width = Line::new(&caption, window).width() + theme::dp(16.);
            let content = div()
                .w(width)
                .h(theme::dp(22.))
                .pt(theme::dp(3.))
                .px(theme::dp(8.))
                .rounded(theme::dp(4.))
                .bg(if main { theme::notice_button() } else { theme::notice() })
                .hover(|style| style.opacity(0.85))
                .child(Paragraph::new(caption, color));
            pressable(("notice", index), content, window, cx)
                .flex_none()
                .on_click(move |_, window, cx| on_click((), window, cx))
        })
        .collect();
    div()
        .size_full()
        .flex()
        .items_center()
        .gap(theme::dp(4.))
        .px(theme::dp(8.))
        .bg(theme::notice())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .pl(theme::dp(4.))
                .truncate()
                .font_family(theme::font())
                .text_size(theme::text_size())
                .line_height(theme::line_height())
                .text_color(theme::on_notice())
                .child(text.into()),
        )
        .children(actions)
        .into_any_element()
}

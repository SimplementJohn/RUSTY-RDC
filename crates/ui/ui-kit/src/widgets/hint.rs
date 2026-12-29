use gpui_kit::*;

use crate::theme;

struct Hint(SharedString);

/// For the `tooltip` of an element.
pub fn hint_view(text: impl Into<SharedString>, cx: &mut App) -> AnyView {
    let text = text.into();
    cx.new(|_| Hint(text)).into()
}

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .mt(px(8.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(4.))
            .border_1()
            .border_color(theme::hint_border())
            .bg(theme::hint())
            .text_color(theme::hint_text())
            .font_family(crate::fonts::TEXT)
            .text_size(px(12.))
            .child(self.0.clone())
    }
}

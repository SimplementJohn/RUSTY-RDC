//! Ctrl+Shift+F: a small bar over the text.

use gpui_kit::{prelude::FluentBuilder, *};
use ui_kit::{
    fonts,
    i18n::tr,
    theme,
    widgets::{TextField, TextFieldEvent, pressable, text},
};

use crate::view::View;

pub struct Search {
    pub field: Entity<TextField>,
    /// The last search found nothing.
    missing: bool,
    _typed: Subscription,
}

impl View {
    pub fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search.is_none() {
            let field = cx.new(TextField::new);
            let typed = cx.subscribe_in(&field, window, |view, _, event, window, cx| match event {
                TextFieldEvent::Changed(_) => {
                    // From the end again, or each letter would go further up.
                    view.terminal.clear_selection();
                    view.find(true, cx);
                }
                TextFieldEvent::Submitted => view.find(!window.modifiers().shift, cx),
            });
            self.search = Some(Search {
                field,
                missing: false,
                _typed: typed,
            });
        }
        if let Some(search) = &self.search {
            search.field.focus_handle(cx).focus(window, cx);
            search.field.update(cx, |field, cx| field.select_all(cx));
        }
        cx.notify();
    }

    pub fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// `back`: towards older lines.
    fn find(&mut self, back: bool, cx: &mut Context<Self>) {
        if let Some(search) = &mut self.search {
            let wanted = search.field.read(cx).text();
            search.missing = !self.terminal.find(&wanted, back) && !wanted.is_empty();
            cx.notify();
        }
    }

    pub fn search_bar(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let search = self.search.as_ref()?;
        let button = |id: &'static str, symbol: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            let content = div()
                .size(theme::dp(21.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(theme::dp(3.))
                .hover(|style| style.bg(theme::row_hover()))
                .font_family(fonts::SYMBOLS)
                .text_size(theme::dp(9.))
                .text_color(theme::text())
                .child(symbol);
            pressable(id, content, window, cx).flex_none()
        };
        let older = button("older", "\u{e70e}", window, cx).on_click(cx.listener(|view, _, _, cx| view.find(true, cx)));
        let newer =
            button("newer", "\u{e70d}", window, cx).on_click(cx.listener(|view, _, _, cx| view.find(false, cx)));
        let close = button("close", "\u{e8bb}", window, cx)
            .on_click(cx.listener(|view, _, window, cx| view.close_search(window, cx)));
        Some(
            div()
                .absolute()
                .top(theme::dp(8.))
                .right(theme::dp(24.))
                .p(theme::dp(5.))
                .flex()
                .items_center()
                .gap(theme::dp(3.))
                .rounded(theme::radius(3.))
                .border_1()
                .border_color(theme::popup_border())
                .bg(theme::popup())
                .shadow_md()
                .occlude()
                .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        view.close_search(window, cx);
                    }
                }))
                .child(div().w(theme::dp(170.)).child(search.field.clone()))
                .when(search.missing, |bar| {
                    bar.child(
                        div()
                            .px(theme::dp(4.))
                            .child(text(tr("Introuvable", "Not found"), theme::text())),
                    )
                })
                .child(older)
                .child(newer)
                .child(close),
        )
    }
}

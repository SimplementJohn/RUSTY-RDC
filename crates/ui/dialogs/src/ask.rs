//! A few questions for one sign-in: a user name, a password, the passphrase of a key, or what an SSH server asks.

use gpui_kit::{prelude::FluentBuilder, *};
use ui_kit::{
    i18n::tr,
    theme,
    widgets::{TextField, button, checkbox, label, text},
};
use zeroize::Zeroizing;

use crate::{
    AskAnswer, Asked,
    frame::{Closer, handler},
    parts,
};

pub const WIDTH: f32 = 400.;

pub struct AskForm {
    asked: Asked,
    fields: Vec<Entity<TextField>>,
    remember: bool,
    closer: Closer<AskAnswer>,
}

impl AskForm {
    pub fn new(asked: Asked, closer: Closer<AskAnswer>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let fields: Vec<_> = asked
            .fields
            .iter()
            .map(|asked| {
                cx.new(|cx| {
                    let mut field = TextField::new(cx);
                    if !asked.visible {
                        field = field.password();
                    }
                    field.set_text(asked.value.clone(), cx);
                    field
                })
            })
            .collect();
        let empty = fields.iter().find(|field| field.read(cx).text().is_empty());
        if let Some(first) = empty.or(fields.first()) {
            first.focus_handle(cx).focus(window, cx);
        }
        Self {
            asked,
            fields,
            remember: false,
            closer,
        }
    }

    fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (asked, field) in self.asked.fields.iter().zip(&self.fields) {
            if asked.required && field.read(cx).text().trim().is_empty() {
                return field.focus_handle(cx).focus(window, cx);
            }
        }
        let answers = self.fields.iter();
        let answer = AskAnswer {
            answers: answers
                .map(|field| Zeroizing::new(field.read(cx).text().to_string()))
                .collect(),
            remember: self.remember,
        };
        self.forget(cx);
        self.closer.close(Some(answer), window, cx);
    }

    fn forget(&mut self, cx: &mut Context<Self>) {
        for field in &self.fields {
            field.update(cx, |field, cx| field.set_text("", cx));
        }
    }
}

impl Render for AskForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let fields: Vec<_> = self
            .asked
            .fields
            .iter()
            .zip(&self.fields)
            .map(|(asked, field)| {
                parts::column(4.)
                    .child(label(&asked.caption, true, window, cx))
                    .child(field.clone())
            })
            .collect();
        let remember = self.asked.remember.map(|caption| {
            let change = handler(cx, |this: &mut Self, remember, _, _| this.remember = remember);
            checkbox("remember", caption, self.remember, true, change, window, cx)
        });
        let accept = handler(cx, |this: &mut Self, (), window, cx| this.accept(window, cx));
        let ok = button("ok", "OK", true, true, accept, window, cx);
        let cancel = handler(cx, |this: &mut Self, (), window, cx| {
            this.forget(cx);
            this.closer.close(None, window, cx);
        });
        let cancel = button("cancel", tr("Annuler", "Cancel"), false, true, cancel, window, cx);
        let asked = &self.asked;
        parts::column(0.)
            .child(
                parts::message_body(12.)
                    .child(parts::heading(asked.heading.clone(), 20.))
                    // It may come from the server: of any length.
                    .when(!asked.text.is_empty(), |body| {
                        body.child(parts::technical("text", asked.text.clone()))
                    })
                    .children(fields)
                    .children(remember.map(|remember| div().w_full().child(remember)))
                    .when(!asked.remark.is_empty(), |body| {
                        body.child(text(asked.remark.clone(), theme::text()))
                    }),
            )
            .child(parts::buttons([ok, cancel]))
    }
}

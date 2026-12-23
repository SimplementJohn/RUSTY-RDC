use engine::SignIn;
use gpui_kit::{prelude::FluentBuilder, *};
use ui_kit::{
    i18n::tr,
    theme,
    widgets::{TextField, button, checkbox, label, text},
};
use zeroize::Zeroizing;

use crate::{
    SignInAnswer,
    frame::{Closer, handler},
    parts,
};

pub const WIDTH: f32 = 400.;

pub struct SignInForm {
    host: String,
    retry: bool,
    username: Entity<TextField>,
    password: Entity<TextField>,
    remember: bool,
    closer: Closer<SignInAnswer>,
}

impl SignInForm {
    pub fn new(
        host: String,
        username: String,
        retry: bool,
        closer: Closer<SignInAnswer>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let known = !username.is_empty();
        let username = cx.new(|cx| {
            let mut field = TextField::new(cx);
            field.set_text(username, cx);
            field
        });
        let password = cx.new(|cx| TextField::new(cx).password());
        let first = if known { &password } else { &username };
        first.focus_handle(cx).focus(window, cx);
        Self {
            host,
            retry,
            username,
            password,
            remember: false,
            closer,
        }
    }

    fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let username = self.username.read(cx).text().trim().to_owned();
        if username.is_empty() {
            self.username.focus_handle(cx).focus(window, cx);
            return;
        }
        let password = Zeroizing::new(self.password.read(cx).text().to_string());
        self.forget_password(cx);
        let answer = SignInAnswer {
            sign_in: SignIn { username, password },
            remember: self.remember,
        };
        self.closer.close(Some(answer), window, cx);
    }

    fn forget_password(&mut self, cx: &mut Context<Self>) {
        self.password.update(cx, |field, cx| field.set_text("", cx));
    }
}

impl Render for SignInForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let explanation = tr(
            "Ces informations d’identification seront utilisées pour vous connecter à {host}.",
            "These credentials will be used to connect to {host}.",
        )
        .replace("{host}", &self.host);
        let remember = checkbox(
            "remember",
            tr("&Mémoriser mes informations", "&Remember me"),
            self.remember,
            true,
            handler(cx, |this, remember, _, _| this.remember = remember),
            window,
            cx,
        );
        let refused = tr(
            "Vos informations d’identification n’ont pas fonctionné",
            "Your credentials did not work",
        );
        let accept = handler(cx, |this: &mut Self, (), window, cx| this.accept(window, cx));
        let ok = button("ok", "OK", true, true, accept, window, cx);
        let cancel = handler(cx, |this: &mut Self, (), window, cx| {
            this.forget_password(cx);
            this.closer.close(None, window, cx);
        });
        let cancel = button("cancel", tr("Annuler", "Cancel"), false, true, cancel, window, cx);
        let mut field = |caption, field: &Entity<TextField>| {
            parts::column(4.)
                .child(label(caption, true, window, cx))
                .child(field.clone())
        };
        parts::column(0.)
            .child(
                parts::message_body(12.)
                    .child(parts::heading(
                        tr("Entrer vos informations d’identification", "Enter your credentials"),
                        20.,
                    ))
                    .child(parts::paragraph(explanation))
                    .child(field(tr("&Nom d’utilisateur :", "&User name:"), &self.username))
                    .child(field(tr("Mot de &passe :", "&Password:"), &self.password))
                    .child(div().w_full().child(remember))
                    .when(self.retry, |body| body.child(text(refused, theme::text()))),
            )
            .child(parts::buttons([ok, cancel]))
    }
}

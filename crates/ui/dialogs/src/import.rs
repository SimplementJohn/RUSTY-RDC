//! What the files of another program hold, before anything is saved.

use gpui_kit::{prelude::FluentBuilder, *};
use rdpfile::Server;
use ui_kit::{
    i18n::tr,
    theme,
    widgets::{button, checkbox, text},
};

use crate::{
    ImportEntry,
    frame::{Closer, handler},
    parts,
};

pub const WIDTH: f32 = 520.;
const ROW: f32 = 26.;
const LIST: f32 = 11. * ROW;

pub struct ImportForm {
    entries: Vec<ImportEntry>,
    /// What was left out, in words.
    remarks: Vec<SharedString>,
    closer: Closer<Vec<Server>>,
}

impl ImportForm {
    pub fn new(entries: Vec<ImportEntry>, remarks: Vec<SharedString>, closer: Closer<Vec<Server>>) -> Self {
        Self {
            entries,
            remarks,
            closer,
        }
    }

    fn chosen(&self) -> usize {
        self.entries.iter().filter(|entry| entry.chosen).count()
    }

    fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = self.entries.iter().filter(|entry| entry.chosen);
        let servers: Vec<_> = chosen.map(|entry| entry.server.clone()).collect();
        if !servers.is_empty() {
            self.closer.close(Some(servers), window, cx);
        }
    }

    fn row(&self, index: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let entry = &self.entries[index];
        let server = &entry.server;
        // An ampersand would be read as an access key.
        let title = server.title().replace('&', "&&");
        let chosen = checkbox(
            ("import", index),
            &title,
            entry.chosen,
            true,
            handler(cx, move |this: &mut Self, chosen, _, _| {
                this.entries[index].chosen = chosen;
            }),
            window,
            cx,
        );
        let detail = if entry.known {
            tr("déjà enregistré", "already saved").to_owned()
        } else if server.name.is_empty() {
            String::new()
        } else {
            server.shown_address().to_owned()
        };
        let cell = |content: String| {
            let line = text(content, theme::disabled_text());
            div().flex_1().min_w_0().truncate().child(line)
        };
        div()
            .w_full()
            .h(theme::dp(ROW))
            .flex()
            .items_center()
            .gap(theme::dp(8.))
            .px(theme::dp(6.))
            .child(div().w(theme::dp(200.)).flex_none().overflow_hidden().child(chosen))
            .child(cell(detail))
            .child(cell(server.tags.join(", ")))
            .into_any_element()
    }
}

impl Render for ImportForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chosen = self.chosen();
        let all = checkbox(
            "all",
            tr("&Tout sélectionner", "Select &all"),
            chosen == self.entries.len(),
            true,
            handler(cx, |this: &mut Self, all, _, _| {
                for entry in &mut this.entries {
                    entry.chosen = all;
                }
            }),
            window,
            cx,
        );
        let form = cx.entity();
        // Two thousand rows at most: only those in sight are drawn.
        let rows = uniform_list("computers", self.entries.len(), move |range, window, cx| {
            form.update(cx, |form, cx| {
                range.map(|index| form.row(index, window, cx)).collect::<Vec<_>>()
            })
        });
        let caption = tr("Importer ({})", "Import ({})").replace("{}", &chosen.to_string());
        let ok = button(
            "ok",
            &caption,
            true,
            chosen > 0,
            handler(cx, |this: &mut Self, (), window, cx| this.accept(window, cx)),
            window,
            cx,
        );
        let cancel = button(
            "cancel",
            tr("Annuler", "Cancel"),
            false,
            true,
            handler(cx, |this: &mut Self, (), window, cx| {
                this.closer.close(None, window, cx)
            }),
            window,
            cx,
        );
        let intro = tr(
            "Les dossiers deviennent des étiquettes. Les mots de passe ne sont pas repris, et le partage des \
             lecteurs, des ports et du micro reste désactivé.",
            "Folders become tags. Passwords are not taken, and drives, ports and the microphone stay unshared.",
        );
        parts::column(0.)
            .child(
                parts::message_body(10.)
                    .child(text(intro, theme::text()))
                    .child(all)
                    .child(
                        div()
                            .w_full()
                            .h(theme::dp(LIST))
                            .p(theme::dp(4.))
                            .rounded(theme::dp(4.))
                            .border_1()
                            .border_color(theme::control_border())
                            .child(rows.size_full()),
                    )
                    .when(!self.remarks.is_empty(), |body| {
                        body.children(self.remarks.iter().map(|remark| text(remark.clone(), theme::text())))
                    }),
            )
            .child(
                parts::bar()
                    .child(div().flex_1())
                    .children([ok, cancel].map(parts::slot)),
            )
    }
}

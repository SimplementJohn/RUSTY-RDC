//! Every widget in every state, to compare with the Windows ones. `gallery [en]`

// No console window beside the one to look at.
#![windows_subsystem = "windows"]

use std::rc::Rc;

use gpui_kit::*;
use ui_kit::{
    icon::icon,
    theme,
    widgets::{
        Handler, TextField, button, checkbox, disclosure, dropdown, group_box, label, radio, slider, tabs, text,
        text_with_links,
    },
};
use win::icons::Icon;

struct Gallery {
    checked: bool,
    choice: usize,
    option: usize,
    position: usize,
    tab: usize,
    expanded: bool,
    clicks: usize,
    fields: Vec<Entity<TextField>>,
}

impl Gallery {
    fn new(cx: &mut Context<Self>) -> Self {
        let recent = ["srv-demo.example", "poste-12.example", "192.0.2.10"]
            .map(SharedString::from)
            .to_vec();
        let combo = cx.new(|cx| TextField::new(cx).history(recent));
        combo.update(cx, |field, cx| field.set_text("srv-demo.example", cx));
        let edit = cx.new(TextField::new);
        edit.update(cx, |field, cx| field.set_placeholder("DOMAINE\\utilisateur", cx));
        let password = cx.new(|cx| TextField::new(cx).password());
        password.update(cx, |field, cx| field.set_text("example", cx));
        let disabled = cx.new(TextField::new);
        disabled.update(cx, |field, cx| {
            field.set_text("DEMO\\alice", cx);
            field.set_enabled(false, cx);
        });
        Self {
            checked: true,
            choice: 0,
            option: 1,
            position: 4,
            tab: 0,
            expanded: false,
            clicks: 0,
            fields: vec![combo, edit, password, disabled],
        }
    }

    fn set<T: 'static>(cx: &Context<Self>, change: fn(&mut Self, T)) -> Handler<T> {
        let this = cx.entity();
        Rc::new(move |value, _, cx| {
            this.update(cx, |this, cx| {
                change(this, value);
                cx.notify();
            });
        })
    }
}

impl Render for Gallery {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let click = Self::set(cx, |this, ()| this.clicks += 1);
        let check = Self::set(cx, |this, on| this.checked = on);
        let options: Vec<SharedString> = (1..=12).map(|index| format!("Option {index}").into()).collect();
        let pick = Self::set(cx, |this, index| this.option = index);
        let slide = Self::set(cx, |this, position| this.position = position);
        let row = || div().flex().gap(px(10.)).items_center();

        let buttons = row()
            .child(button("default", "&Par défaut", true, true, click.clone(), window, cx))
            .child(button("plain", "&Normal", false, true, click.clone(), window, cx))
            .child(button("disabled", "Désactivé", false, false, click, window, cx));
        let boxes = row()
            .child(checkbox(
                "on-off",
                "Case à &cocher",
                self.checked,
                true,
                check.clone(),
                window,
                cx,
            ))
            .child(checkbox("box-on", "Désactivée", true, false, check.clone(), window, cx))
            .child(checkbox("box-off", "Désactivée", false, false, check, window, cx));
        let mut radios = row();
        for (index, name) in ["Bouton &un", "Bouton &deux", "Désactivé"].into_iter().enumerate() {
            let this = cx.entity();
            let choose: Handler<()> = Rc::new(move |(), _, cx| {
                this.update(cx, |this, cx| {
                    this.choice = index;
                    cx.notify();
                });
            });
            radios = radios.child(radio(
                ("radio", index),
                name,
                self.choice == index,
                index < 2,
                choose,
                window,
                cx,
            ));
        }
        let lists = row()
            .child(dropdown(
                "list",
                options.clone(),
                self.option,
                true,
                pick.clone(),
                window,
                cx,
            ))
            .child(dropdown("list-off", options, 2, false, pick, window, cx));
        let sliders = row()
            .child(slider("slider", 12, self.position, true, slide.clone(), window, cx))
            .child(slider("slider-off", 12, 12, false, slide, window, cx));
        let links = text_with_links(
            "links",
            "Un texte assez long pour passer à la ligne, avec [un lien] et [un autre].",
            Self::set(cx, |this, _| this.clicks += 1),
            window,
            cx,
        );
        let more = disclosure(
            "more",
            if self.expanded {
                "Masquer les &options"
            } else {
                "Afficher les &options"
            },
            self.expanded,
            true,
            Self::set(cx, |this, ()| this.expanded = !this.expanded),
            window,
            cx,
        );
        let icons = [
            Icon::App,
            Icon::LogonSettings,
            Icon::ConnectionFile,
            Icon::DisplayConfig,
            Icon::Colors,
            Icon::Audio,
            Icon::Keyboard,
            Icon::LocalDevices,
            Icon::Performance,
            Icon::ServerAuth,
            Icon::Gateway,
            Icon::UserAuth,
            Icon::Warning,
            Icon::Error,
        ];
        let icons = div().flex().children(icons.map(|which| icon(which, 32., window)));
        let page = div()
            .p(px(10.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(buttons)
            .child(boxes)
            .child(radios)
            .child(lists)
            .child(sliders)
            .child(label("Nom de l’o&rdinateur :", true, window, cx))
            .children(self.fields.iter().cloned())
            .child(div().w(px(250.)).child(links))
            .child(text("Texte désactivé", theme::disabled_text()))
            .child(more)
            .child(text(format!("{} clic(s)", self.clicks), theme::text()))
            .child(icons)
            .child(div().h(px(60.)).child(group_box(
                "Groupe",
                div().p(px(20.)).child(text("Contenu", theme::text())),
            )));
        let tabs = tabs(
            "tabs",
            vec!["Général".into(), "Affichage".into(), "Avancé".into()],
            self.tab,
            px(400.),
            page,
            Self::set(cx, |this, tab| this.tab = tab),
            window,
            cx,
        );
        div().size_full().p(px(8.)).bg(theme::face()).child(tabs)
    }
}

fn main() {
    ui_kit::i18n::set_french(!std::env::args().any(|argument| argument == "en"));
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        let bounds = Bounds::centered(None, size(px(480.), px(640.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        gpui_kit::open_window(options, cx, |_, cx| cx.new(Gallery::new)).detach_and_log_err(cx);
    });
}

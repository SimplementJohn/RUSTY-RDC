use gpui_kit::*;
use ui_kit::{
    i18n::tr,
    theme,
    widgets::{Handler, button, checkbox},
};

use crate::{
    ResourceChoice,
    drives::{DriveChoice, Tick},
    frame::{Closer, handler},
    parts,
};

pub const WIDTH: f32 = 380.;
const ROW: f32 = 18.;
const INDENT: f32 = 16.;

pub struct Resources {
    smart_cards: bool,
    webauthn: bool,
    ports: bool,
    drives: DriveChoice,
    expanded: bool,
    closer: Closer<ResourceChoice>,
}

impl Resources {
    pub fn new(current: ResourceChoice, present: Vec<(char, String)>, closer: Closer<ResourceChoice>) -> Self {
        let drives = DriveChoice::new(&current.drives, present);
        Self {
            smart_cards: current.smart_cards,
            webauthn: current.webauthn,
            ports: current.ports,
            // The box of the group alone would not tell which.
            expanded: drives.tick() == Tick::Some,
            drives,
            closer,
        }
    }

    fn row(
        id: impl Into<ElementId>,
        level: f32,
        label: &str,
        ticked: bool,
        on_change: Handler<bool>,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        Self::row_if(true, id, level, label, ticked, on_change, window, cx)
    }

    #[expect(clippy::too_many_arguments)]
    fn row_if(
        available: bool,
        id: impl Into<ElementId>,
        level: f32,
        label: &str,
        ticked: bool,
        on_change: Handler<bool>,
        window: &mut Window,
        cx: &mut App,
    ) -> Div {
        let mark = checkbox(id, label, ticked && available, available, on_change, window, cx);
        div()
            .relative()
            .flex_none()
            .w_full()
            .h(theme::dp(ROW))
            .pl(theme::dp(INDENT * level))
            .child(mark)
    }

    fn drives_row(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let tick = self.drives.tick();
        let set_all = handler(cx, |this: &mut Self, ticked, _, _| this.drives.set_all(ticked));
        let row = Self::row(
            "drives",
            1.,
            tr("&Lecteurs", "Dri&ves"),
            tick == Tick::All,
            set_all,
            window,
            cx,
        );
        // Neither ticked nor empty: a square in the box.
        let partly = (tick == Tick::Some).then(|| {
            div()
                .absolute()
                .left(theme::dp(INDENT + 3.))
                .top(theme::dp((ROW - 7.) / 2.))
                .size(theme::dp(7.))
                .bg(theme::accent())
        });
        let toggle = handler(cx, |this: &mut Self, (), _, _| this.expanded = !this.expanded);
        let sign = div()
            .id("expand")
            .absolute()
            .left_0()
            .top(theme::dp((ROW - 11.) / 2.))
            .size(theme::dp(11.))
            .border_1()
            .border_color(theme::disabled_text())
            .bg(theme::field())
            .child(
                line()
                    .left(theme::dp(2.))
                    .top(theme::dp(4.))
                    .w(theme::dp(5.))
                    .h(theme::dp(1.)),
            )
            .children((!self.expanded).then(|| {
                line()
                    .left(theme::dp(4.))
                    .top(theme::dp(2.))
                    .w(theme::dp(1.))
                    .h(theme::dp(5.))
            }))
            .on_click(move |_, window, cx| toggle((), window, cx));
        row.children(partly)
            .child(sign)
            // As in a tree: the arrows open and close the branch that has the focus.
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "right" => this.expanded = true,
                    "left" => this.expanded = false,
                    _ => return,
                }
                cx.stop_propagation();
                cx.notify();
            }))
    }

    fn drive_rows(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let mut rows = Vec::new();
        for (index, (letter, label, ticked)) in self.drives.present.iter().enumerate() {
            let label = if label.is_empty() {
                tr("Lecteur", "Drive")
            } else {
                label
            };
            // An ampersand of a volume is not an access key.
            let mut label = label.replace('&', "&&");
            if letter.is_ascii_alphabetic() {
                label.push_str(&format!(" ({letter}:)"));
            }
            let set = handler(cx, move |this: &mut Self, ticked, _, _| {
                this.drives.present[index].2 = ticked
            });
            rows.push(Self::row(("drive", index), 2., &label, *ticked, set, window, cx));
        }
        rows.push(Self::row(
            "later",
            2.,
            tr(
                "Lecteurs que je connecterai &ultérieurement",
                "Drives that I plug in la&ter",
            ),
            self.drives.later,
            handler(cx, |this: &mut Self, ticked, _, _| this.drives.later = ticked),
            window,
            cx,
        ));
        rows
    }

    fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let nothing = DriveChoice::new(&Default::default(), Vec::new());
        let answer = ResourceChoice {
            smart_cards: self.smart_cards,
            webauthn: self.webauthn,
            ports: self.ports,
            drives: std::mem::replace(&mut self.drives, nothing).into_drives(),
        };
        self.closer.close(Some(answer), window, cx);
    }
}

/// Smart cards, ports and security keys only work on Windows so far.
const HAS_ALL: bool = cfg!(windows);

fn line() -> Div {
    div().absolute().bg(theme::text())
}

impl Render for Resources {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let smart_cards = Self::row_if(
            HAS_ALL,
            "smart-cards",
            1.,
            tr(
                "&Cartes à puce ou Windows Hello Entreprise",
                "&Smart cards or Windows Hello for Business",
            ),
            self.smart_cards,
            handler(cx, |this, ticked, _, _| this.smart_cards = ticked),
            window,
            cx,
        );
        let webauthn = Self::row_if(
            HAS_ALL,
            "webauthn",
            1.,
            tr(
                "&WebAuthn (Windows Hello ou clés de sécurité)",
                "&WebAuthn (Windows Hello or security keys)",
            ),
            self.webauthn,
            handler(cx, |this, ticked, _, _| this.webauthn = ticked),
            window,
            cx,
        );
        let ports = Self::row_if(
            HAS_ALL,
            "ports",
            1.,
            tr("&Ports", "&Ports"),
            self.ports,
            handler(cx, |this, ticked, _, _| this.ports = ticked),
            window,
            cx,
        );
        let drives = self.drives_row(window, cx);
        let each_drive = if self.expanded {
            self.drive_rows(window, cx)
        } else {
            Vec::new()
        };
        let list = div()
            .id("list")
            .w_full()
            .h(theme::dp(200.))
            .p(theme::dp(6.))
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .border_1()
            .border_color(theme::control_border())
            .bg(theme::field())
            .child(smart_cards)
            .child(webauthn)
            .child(ports)
            .child(drives)
            .children(each_drive);

        let accept = handler(cx, |this: &mut Self, (), window, cx| this.accept(window, cx));
        let ok = button("ok", "OK", true, true, accept, window, cx);
        let cancel = button(
            "cancel",
            tr("Annuler", "Cancel"),
            false,
            true,
            self.closer.cancel(),
            window,
            cx,
        );
        let explanation = tr(
            "Sélectionnez les appareils et les ressources de cet ordinateur que vous voulez utiliser au cours de votre \
             session à distance.",
            "Choose the devices and resources on this computer that you want to use in your remote session.",
        );
        parts::column(0.)
            .child(div().w_full().p(theme::dp(parts::MARGIN)).pb_0().child(parts::group(
                tr("Ressources et périphériques locaux", "Local devices and resources"),
                parts::column(8.).child(parts::paragraph(explanation)).child(list),
            )))
            .child(parts::buttons([ok, cancel]))
    }
}

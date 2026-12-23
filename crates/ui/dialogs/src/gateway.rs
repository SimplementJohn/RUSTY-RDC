use gpui_kit::*;
use rdpfile::{Gateway, GatewayLogon, GatewayUsage};
use ui_kit::{
    i18n::tr,
    theme,
    widgets::{TextField, button, checkbox, dropdown, label, radio},
};

use crate::{
    frame::{Closer, handler},
    message, parts,
};

pub const WIDTH: f32 = 470.;
const CAPTION: f32 = 180.;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Automatic,
    Use,
    Never,
}

const LOGONS: [GatewayLogon; 3] = [
    GatewayLogon::AskPassword,
    GatewayLogon::SmartCard,
    GatewayLogon::SelectLater,
];

pub struct GatewayForm {
    mode: Mode,
    /// Kept while another mode is chosen.
    bypass_local: bool,
    host: Entity<TextField>,
    logon: GatewayLogon,
    share_credentials: bool,
    closer: Closer<Gateway>,
}

impl GatewayForm {
    pub fn new(current: Gateway, closer: Closer<Gateway>, cx: &mut Context<Self>) -> Self {
        let (mode, bypass_local) = match current.usage {
            GatewayUsage::Automatic => (Mode::Automatic, true),
            GatewayUsage::Use { bypass_local } => (Mode::Use, bypass_local),
            GatewayUsage::Never => (Mode::Never, true),
        };
        let host = cx.new(|cx| {
            let mut field = TextField::new(cx);
            field.set_text(current.host, cx);
            field.set_enabled(mode == Mode::Use, cx);
            field
        });
        Self {
            mode,
            bypass_local,
            host,
            logon: current.logon,
            share_credentials: current.share_credentials,
            closer,
        }
    }

    fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        self.mode = mode;
        self.host
            .update(cx, |field, cx| field.set_enabled(mode == Mode::Use, cx));
    }

    fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = settings(
            self.mode,
            self.bypass_local,
            &self.host.read(cx).text(),
            self.logon,
            self.share_credentials,
        );
        if let Some(answer) = answer {
            self.closer.close(Some(answer), window, cx);
            return;
        }
        self.host.focus_handle(cx).focus(window, cx);
        message(
            win::window::hwnd(window),
            parts::app_title(),
            tr(
                "Le nom du serveur de passerelle Bureau à distance est vide. Entrez un nom de serveur valide.",
                "The Remote Desktop Gateway server name is blank. Enter a valid server name.",
            ),
            Box::new(|_, _| {}),
            cx,
        );
    }

    fn mode_row(&self, mode: Mode, label: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let select = handler(cx, move |this: &mut Self, (), _, cx| this.set_mode(mode, cx));
        div()
            .w_full()
            .child(radio(label, label, self.mode == mode, true, select, window, cx))
    }

    /// What belongs to [`Mode::Use`].
    fn server(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let enabled = self.mode == Mode::Use;
        let methods = vec![
            tr("Demander le mot de passe (NTLM)", "Ask for password (NTLM)").into(),
            tr(
                "Carte à puce ou Windows Hello Entreprise",
                "Smart card or Windows Hello for Business",
            )
            .into(),
            tr("Autoriser la sélection ultérieure", "Allow me to select later").into(),
        ];
        let selected = LOGONS.iter().position(|logon| *logon == self.logon).unwrap_or(0);
        let mut row = |caption, field: AnyElement| {
            div()
                .w_full()
                .flex()
                .items_center()
                .child(
                    div()
                        .flex_none()
                        .w(theme::dp(CAPTION))
                        .child(label(caption, enabled, window, cx)),
                )
                .child(div().flex_1().min_w_0().child(field))
        };
        let host = row(
            tr("Nom du &serveur :", "&Server name:"),
            self.host.clone().into_any_element(),
        );
        // The caption comes first: its access key goes to the widget after it.
        let method = row(
            tr("&Méthode d’ouverture de session :", "&Logon method:"),
            div().h(theme::dp(21.)).into_any_element(),
        );
        let list = dropdown(
            "logon",
            methods,
            selected,
            enabled,
            handler(cx, |this: &mut Self, index: usize, _, _| {
                if let Some(logon) = LOGONS.get(index) {
                    this.logon = *logon;
                }
            }),
            window,
            cx,
        );
        let bypass = checkbox(
            "bypass",
            tr(
                "&Ignorer le serveur de passerelle Bureau à distance pour les adresses locales",
                "&Bypass RD Gateway server for local addresses",
            ),
            self.bypass_local,
            enabled,
            handler(cx, |this: &mut Self, ticked, _, _| this.bypass_local = ticked),
            window,
            cx,
        );
        parts::column(7.)
            .pl(theme::dp(18.))
            .child(host)
            .child(
                method.relative().child(
                    div()
                        .absolute()
                        .left(theme::dp(CAPTION))
                        .right_0()
                        .top_0()
                        .h(theme::dp(21.))
                        .child(list),
                ),
            )
            .child(div().w_full().child(bypass))
    }
}

/// `None` when the server has no name although it is to be used.
fn settings(mode: Mode, bypass_local: bool, host: &str, logon: GatewayLogon, share: bool) -> Option<Gateway> {
    let host = host.trim();
    let usage = match mode {
        Mode::Use if host.is_empty() => return None,
        Mode::Use => GatewayUsage::Use { bypass_local },
        Mode::Automatic => GatewayUsage::Automatic,
        Mode::Never => GatewayUsage::Never,
    };
    Some(Gateway {
        usage,
        host: host.to_owned(),
        logon,
        share_credentials: share,
    })
}

impl Render for GatewayForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let automatic = self.mode_row(
            Mode::Automatic,
            tr(
                "Détecter &automatiquement les paramètres du serveur de passerelle Bureau à distance",
                "&Automatically detect RD Gateway server settings",
            ),
            window,
            cx,
        );
        let use_these = self.mode_row(
            Mode::Use,
            tr(
                "&Utiliser ces paramètres de serveur de passerelle Bureau à distance :",
                "&Use these RD Gateway server settings:",
            ),
            window,
            cx,
        );
        let server = self.server(window, cx);
        let never = self.mode_row(
            Mode::Never,
            tr(
                "&Ne pas utiliser de serveur de passerelle Bureau à distance",
                "Do &not use an RD Gateway server",
            ),
            window,
            cx,
        );
        let share = checkbox(
            "share",
            tr(
                "Utiliser mes informations d’identification de &passerelle Bureau à distance pour l’ordinateur distant",
                "Use my RD Gateway &credentials for the remote computer",
            ),
            self.share_credentials,
            self.mode != Mode::Never,
            handler(cx, |this: &mut Self, ticked, _, _| this.share_credentials = ticked),
            window,
            cx,
        );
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
        parts::column(0.)
            .child(
                parts::column(10.)
                    .p(theme::dp(parts::MARGIN))
                    .pb_0()
                    .child(parts::group(
                        tr("Paramètres de connexion", "Connection settings"),
                        parts::column(8.)
                            .child(automatic)
                            .child(use_these)
                            .child(server)
                            .child(never),
                    ))
                    .child(parts::group(
                        tr("Paramètres d’ouverture de session", "Logon settings"),
                        share,
                    )),
            )
            .child(parts::buttons([ok, cancel]))
    }
}

#[cfg(test)]
mod tests {
    use super::{Gateway, GatewayLogon, GatewayUsage, Mode, settings};

    fn with(mode: Mode, host: &str) -> Option<Gateway> {
        settings(mode, true, host, GatewayLogon::SmartCard, false)
    }

    #[test]
    fn a_server_to_use_needs_a_name() {
        assert!(with(Mode::Use, "").is_none());
        assert!(with(Mode::Use, "  ").is_none());
        let gateway = with(Mode::Use, " gw.example ").unwrap();
        assert_eq!(gateway.host, "gw.example");
        assert_eq!(gateway.usage, GatewayUsage::Use { bypass_local: true });
        assert_eq!(gateway.logon, GatewayLogon::SmartCard);
    }

    #[test]
    fn the_name_is_kept_when_the_server_is_not_used() {
        assert_eq!(with(Mode::Automatic, "").unwrap().usage, GatewayUsage::Automatic);
        let gateway = with(Mode::Never, "gw.example").unwrap();
        assert_eq!(
            (gateway.usage, gateway.host.as_str()),
            (GatewayUsage::Never, "gw.example")
        );
    }
}

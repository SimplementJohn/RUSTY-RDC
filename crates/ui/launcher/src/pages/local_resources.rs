use gpui_kit::*;
use rdpfile::KeyboardHook;
use ui_kit::{
    i18n::tr,
    widgets::{button, checkbox, dropdown, label},
};
use win::icons::Icon;

use super::{group, page, paragraph, picture};
use crate::{Launcher, LauncherEvent, layout::place};

/// In the order of the list.
const HOOKS: [KeyboardHook; 3] = [
    KeyboardHook::ThisComputer,
    KeyboardHook::RemoteComputer,
    KeyboardHook::FullScreenOnly,
];

impl Launcher {
    pub(crate) fn local_resources_page(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let enabled = !self.busy;
        page()
            .child(group(
                (2, 4, 250, 44),
                tr("Sortie audio de l’ordinateur distant", "Remote audio"),
            ))
            .child(picture(14, 15, Icon::Audio, window))
            .child(paragraph(
                (47, 15, 192, 10),
                tr(
                    "Configurer les paramètres audio de l’ordinateur distant.",
                    "Configure remote audio settings.",
                ),
            ))
            .child(place(
                (47, 28, 65, 14),
                button(
                    "audio",
                    tr("&Paramètres...", "&Settings..."),
                    false,
                    enabled,
                    Self::send(cx, || LauncherEvent::AudioSettings),
                    window,
                    cx,
                ),
            ))
            .child(group((2, 50, 250, 53), tr("Clavier", "Keyboard")))
            .child(picture(14, 61, Icon::Keyboard, window))
            .child(place(
                (47, 59, 172, 15),
                label(
                    tr(
                        "Appliquer les combinaisons de &touches Windows\u{a0}:",
                        "Apply Windows &key combinations:",
                    ),
                    enabled,
                    window,
                    cx,
                ),
            ))
            .child(place(
                (47, 71, 164, 13),
                dropdown(
                    "keyboard",
                    vec![
                        tr("Sur cet ordinateur", "On this computer").into(),
                        tr("Sur l’ordinateur distant", "On the remote computer").into(),
                        tr("En mode plein écran uniquement", "Only when using the full screen").into(),
                    ],
                    HOOKS
                        .iter()
                        .position(|hook| *hook == self.settings.keyboard)
                        .unwrap_or(0),
                    enabled,
                    Self::edit(cx, |settings, index: usize| settings.keyboard = HOOKS[index]),
                    window,
                    cx,
                ),
            ))
            .child(paragraph(
                (47, 88, 172, 10),
                tr("Exemple\u{a0}: ALT+TAB", "Example: ALT+TAB"),
            ))
            .child(group(
                (2, 105, 250, 70),
                tr("Ressources et périphériques locaux", "Local devices and resources"),
            ))
            .child(picture(14, 116, Icon::LocalDevices, window))
            .child(paragraph(
                (47, 116, 190, 24),
                tr(
                    "Choisissez les périphériques et les ressources que vous souhaitez utiliser dans la session à \
                     distance.",
                    "Choose the devices and resources that you want to use in your remote session.",
                ),
            ))
            .child(place(
                (47, 139, 83, 8),
                checkbox(
                    "printers",
                    tr("&Imprimantes", "Prin&ters"),
                    self.settings.printers,
                    enabled,
                    Self::edit(cx, |settings, on| settings.printers = on),
                    window,
                    cx,
                ),
            ))
            .child(place(
                (140, 139, 83, 8),
                checkbox(
                    "clipboard",
                    tr("P&resse-papiers", "C&lipboard"),
                    self.settings.clipboard,
                    enabled,
                    Self::edit(cx, |settings, on| settings.clipboard = on),
                    window,
                    cx,
                ),
            ))
            .child(place(
                (47, 155, 65, 14),
                button(
                    "more",
                    tr("A&utres...", "&More..."),
                    false,
                    enabled,
                    Self::send(cx, || LauncherEvent::MoreResources),
                    window,
                    cx,
                ),
            ))
    }
}

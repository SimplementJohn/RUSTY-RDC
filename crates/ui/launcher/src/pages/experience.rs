use gpui_kit::*;
use rdpfile::{ConnectionSpeed, Experience, Settings};
use ui_kit::{
    i18n::tr,
    widgets::{checkbox, dropdown, label},
};
use win::icons::Icon;

use super::{group, page, paragraph, picture};
use crate::{Launcher, layout::place, sign_in::if_french};

/// In the order of the list.
const SPEEDS: [ConnectionSpeed; 7] = [
    ConnectionSpeed::Modem,
    ConnectionSpeed::LowBroadband,
    ConnectionSpeed::Satellite,
    ConnectionSpeed::HighBroadband,
    ConnectionSpeed::Wan,
    ConnectionSpeed::Lan,
    ConnectionSpeed::AutoDetect,
];

struct Feature {
    id: &'static str,
    label: &'static str,
    get: fn(&Experience) -> bool,
    set: fn(&mut Settings, bool),
}

/// In the order of the tab.
fn features() -> [Feature; 6] {
    [
        Feature {
            id: "wallpaper",
            label: tr("Arr&ière-plan du Bureau", "Desktop &background"),
            get: |experience| experience.wallpaper,
            set: |settings, on| settings.experience.wallpaper = on,
        },
        Feature {
            id: "font-smoothing",
            label: tr("Lissage des &polices", "&Font smoothing"),
            get: |experience| experience.font_smoothing,
            set: |settings, on| settings.experience.font_smoothing = on,
        },
        Feature {
            id: "composition",
            label: tr("Composition du &Bureau", "&Desktop composition"),
            get: |experience| experience.desktop_composition,
            set: |settings, on| settings.experience.desktop_composition = on,
        },
        Feature {
            id: "window-drag",
            label: tr(
                "A&fficher le contenu des fenêtres pendant leur déplacement",
                "&Show window contents while dragging",
            ),
            get: |experience| experience.window_drag,
            set: |settings, on| settings.experience.window_drag = on,
        },
        Feature {
            id: "animations",
            label: tr("Animation des &menus et des fenêtres", "&Menu and window animation"),
            get: |experience| experience.menu_animations,
            set: |settings, on| settings.experience.menu_animations = on,
        },
        Feature {
            id: "themes",
            label: tr("Styles &visuels", "&Visual styles"),
            get: |experience| experience.themes,
            set: |settings, on| settings.experience.themes = on,
        },
    ]
}

impl Launcher {
    pub(crate) fn experience_page(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let enabled = !self.busy;
        let automatic = self.settings.speed == ConnectionSpeed::AutoDetect;
        let list_top = if_french(32, 28);

        let mut features_box = page();
        for (index, feature) in features().into_iter().enumerate() {
            let top = 59 + 13 * index as i32;
            features_box = features_box.child(if automatic {
                // The connection decides: there is nothing to tick.
                let name = SharedString::from(feature.label.replace('&', ""));
                place((54, top + 2, 190, 10), label(&name, enabled, window, cx))
            } else {
                place(
                    (if_french(29, 43), top, 213, 12),
                    checkbox(
                        feature.id,
                        feature.label,
                        (feature.get)(&self.settings.experience),
                        enabled,
                        Self::edit(cx, feature.set),
                        window,
                        cx,
                    ),
                )
            });
        }

        page()
            .child(group((2, 4, 250, 140), tr("Performances", "Performance")))
            .child(picture(13, 16, Icon::Performance, window))
            .child(place(
                (43, if_french(13, 16), 201, 17),
                label(
                    tr(
                        "Indi&quez votre vitesse de connexion pour optimiser les performances.",
                        "Choose your connection speed to optimize &performance.",
                    ),
                    enabled,
                    window,
                    cx,
                ),
            ))
            .child(place(
                (43, list_top, 180, 13),
                dropdown(
                    "speed",
                    vec![
                        tr("Modem (56\u{a0}Kbits/s)", "Modem (56 kbps)").into(),
                        tr(
                            "Bas débit (256 Kbits/s - 2 Mbits/s)",
                            "Low-speed broadband (256 kbps - 2 Mbps)",
                        )
                        .into(),
                        tr(
                            "Satellite (2 Mbits/s - 16 Mbits/s avec forte latence)",
                            "Satellite (2 Mbps - 16 Mbps with high latency)",
                        )
                        .into(),
                        tr(
                            "Haut débit (2 Mbits/s - 10 Mbits/s)",
                            "High-speed broadband (2 Mbps - 10 Mbps)",
                        )
                        .into(),
                        tr(
                            "WAN (10 Mbits/s ou plus avec forte latence)",
                            "WAN (10 Mbps or higher with high latency)",
                        )
                        .into(),
                        tr("LAN (10 Mbits/s ou plus)", "LAN (10 Mbps or higher)").into(),
                        tr(
                            "Détecter automatiquement la qualité de la connexion",
                            "Detect connection quality automatically",
                        )
                        .into(),
                    ],
                    SPEEDS
                        .iter()
                        .position(|speed| *speed == self.settings.speed)
                        .unwrap_or(0),
                    enabled,
                    Self::edit(cx, |settings, index: usize| {
                        settings.speed = SPEEDS[index];
                        settings.experience = SPEEDS[index].preset();
                    }),
                    window,
                    cx,
                ),
            ))
            .child(paragraph(
                (43, 47, 201, 10),
                if automatic {
                    tr(
                        "Fonctionnalités dépendant de la qualité de la connexion :",
                        "Connection quality-dependent features:",
                    )
                } else {
                    tr("Autoriser les fonctionnalités suivantes\u{a0}:", "Allow the following:")
                },
            ))
            .child(features_box)
            .child(place(
                (2, 152, 169, 12),
                checkbox(
                    "bitmap-cache",
                    tr("Mise en cac&he permanente des bitmaps", "Persistent bitm&ap caching"),
                    self.settings.bitmap_cache,
                    enabled,
                    Self::edit(cx, |settings, on| settings.bitmap_cache = on),
                    window,
                    cx,
                ),
            ))
            .child(place(
                (2, 165, 169, 12),
                checkbox(
                    "reconnect",
                    tr(
                        "R&établir la connexion si elle est interrompue",
                        "R&econnect if the connection is dropped",
                    ),
                    self.settings.reconnect,
                    enabled,
                    Self::edit(cx, |settings, on| settings.reconnect = on),
                    window,
                    cx,
                ),
            ))
    }
}

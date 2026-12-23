use std::rc::Rc;

use gpui_kit::*;
use rdpfile::{ColorDepth, DisplaySize, Settings};
use ui_kit::{
    i18n::tr,
    theme,
    widgets::{checkbox, dropdown, label, slider, text},
};
use win::icons::Icon;

use super::{group, page, paragraph, picture};
use crate::{
    Launcher,
    layout::{place, x, y},
    sign_in::if_french,
};

const DEPTHS: [ColorDepth; 4] = [
    ColorDepth::High15,
    ColorDepth::High16,
    ColorDepth::True24,
    ColorDepth::Highest32,
];

fn depth_position(depth: ColorDepth) -> usize {
    DEPTHS.iter().position(|known| *known == depth).unwrap_or(0)
}

impl Launcher {
    pub(crate) fn display_page(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let enabled = !self.busy;
        let all_monitors = self.settings.all_monitors;
        // All monitors means full screen, whatever the size kept for later.
        let display = if all_monitors {
            DisplaySize::FullScreen
        } else {
            self.settings.display
        };
        let sizes = self.environment.sizes.clone();
        let this = cx.entity();
        let size_text = match display {
            DisplaySize::FullScreen => tr("Plein écran", "Full Screen").to_owned(),
            DisplaySize::Fixed { width, height } => {
                format!("{width} {} {height} {}", tr("par", "by"), tr("pixels", "pixels"))
            }
        };
        let label_bounds = if_french((73, 57, 78, 10), (47, 57, 125, 10));

        page()
            .child(group(
                (2, 4, 250, 85),
                tr("Configuration de l’affichage", "Display configuration"),
            ))
            .child(picture(13, 16, Icon::DisplayConfig, window))
            .child(place(
                (43, 16, if_french(203, 194), 16),
                label(
                    tr(
                        "Choisissez la &taille de votre Bureau à distance. Déplacez le curseur à l’extrême droite pour \
                         utiliser la totalité de l’écran.",
                        "Choose the &size of your remote desktop. Drag the slider all the way to the right to use the \
                         full screen.",
                    ),
                    enabled,
                    window,
                    cx,
                ),
            ))
            .child(paragraph((44, 38, 22, 12), tr("Petit", "Small")))
            .child(place(
                (68, 36, 84, 19),
                slider(
                    "size",
                    sizes.len(),
                    slider_position(display, &sizes),
                    enabled && !all_monitors,
                    Rc::new(move |position: usize, _, cx| {
                        this.update(cx, |this, cx| {
                            this.settings.display = size_at(position, &this.environment.sizes);
                            cx.notify();
                        });
                    }),
                    window,
                    cx,
                ),
            ))
            .child(paragraph((156, 38, 42, 12), tr("Grand", "Large")))
            .child(
                div()
                    .absolute()
                    .left(x(label_bounds.0))
                    // Centred in its ten units, unlike the other texts.
                    .top(y(label_bounds.1) + theme::dp(1.))
                    .w(x(label_bounds.2))
                    .flex()
                    .justify_center()
                    .child(text(size_text, theme::text())),
            )
            .child(place(
                (43, 72, 202, 10),
                checkbox(
                    "all-monitors",
                    tr(
                        "&Utiliser tous les moniteurs pour la session à distance",
                        "&Use all my monitors for the remote session",
                    ),
                    all_monitors,
                    enabled,
                    Self::edit(cx, |settings: &mut Settings, all| settings.all_monitors = all),
                    window,
                    cx,
                ),
            ))
            .child(group((2, 93, 250, 48), tr("Couleurs", "Colors")))
            .child(picture(13, 105, Icon::Colors, window))
            .child(place(
                (43, 104, 202, 10),
                label(
                    tr(
                        "Choisir l’intensité de la couleur &de la session à distance.",
                        "Choose the &color depth of the remote session.",
                    ),
                    enabled,
                    window,
                    cx,
                ),
            ))
            .child(place(
                (43, 116, 113, 13),
                dropdown(
                    "depth",
                    vec![
                        tr("32768 couleurs (15 bits)", "High Color (15 bit)").into(),
                        tr("65536 couleurs (16 bits)", "High Color (16 bit)").into(),
                        tr("Couleurs vraies (24 bits)", "True Color (24 bit)").into(),
                        tr("Qualité optimale (32 bits)", "Highest Quality (32 bit)").into(),
                    ],
                    depth_position(self.settings.color_depth),
                    enabled,
                    Self::edit(cx, |settings, index: usize| settings.color_depth = DEPTHS[index]),
                    window,
                    cx,
                ),
            ))
            .child(place(
                (2, 146, 246, 10),
                checkbox(
                    "connection-bar",
                    tr(
                        "Afficher la &barre de connexion en cas de mode plein écran",
                        "Display the connection &bar when I use the full screen",
                    ),
                    self.settings.connection_bar,
                    enabled,
                    Self::edit(cx, |settings, shown| settings.connection_bar = shown),
                    window,
                    cx,
                ),
            ))
    }
}

fn size_at(position: usize, sizes: &[(u16, u16)]) -> DisplaySize {
    sizes
        .get(position)
        .map_or(DisplaySize::FullScreen, |&(width, height)| DisplaySize::Fixed {
            width,
            height,
        })
}

/// The position of a size that is not offered, read from a file, is that of the next smaller one.
fn slider_position(display: DisplaySize, sizes: &[(u16, u16)]) -> usize {
    match display {
        DisplaySize::FullScreen => sizes.len(),
        DisplaySize::Fixed { width, height } => sizes
            .iter()
            .position(|&size| size == (width, height))
            .or_else(|| sizes.iter().rposition(|&size| size.0 <= width && size.1 <= height))
            .unwrap_or(0),
    }
}

#[cfg(test)]
mod tests {
    use super::{DEPTHS, DisplaySize, depth_position, size_at, slider_position};

    const SIZES: [(u16, u16); 3] = [(640, 480), (800, 600), (1920, 1080)];

    #[test]
    fn slider_ends_on_full_screen() {
        for position in 0..=SIZES.len() {
            assert_eq!(slider_position(size_at(position, &SIZES), &SIZES), position);
        }
        assert_eq!(size_at(3, &SIZES), DisplaySize::FullScreen);
    }

    #[test]
    fn unknown_size_sits_on_the_next_smaller_one() {
        let at = |width, height| slider_position(DisplaySize::Fixed { width, height }, &SIZES);
        assert_eq!((at(1600, 900), at(320, 200)), (1, 0));
    }

    #[test]
    fn the_list_shows_the_depth_of_the_settings() {
        for (index, depth) in DEPTHS.into_iter().enumerate() {
            assert_eq!(depth_position(depth), index);
        }
    }
}

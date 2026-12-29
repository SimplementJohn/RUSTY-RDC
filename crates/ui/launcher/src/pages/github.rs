use std::rc::Rc;

use gpui_kit::*;
use ui_kit::{
    host,
    i18n::{self, Language, decimal, tr},
    icon::logo,
    theme::{self, Appearance, Material, Style},
    widgets::{Handler, button, checkbox, dropdown, progress_bar, slider, text, text_with_links},
};

use super::{group, page};
use crate::{
    Launcher, LauncherEvent, UpdateState,
    layout::{place, x, y},
};

const STYLES: [Style; 3] = [Style::Rewind, Style::Original, Style::Rusty];
const MATERIALS: [Material; 5] = [
    Material::Mica,
    Material::MicaAlt,
    Material::Acrylic,
    Material::Solid,
    Material::Glass,
];

impl Launcher {
    pub(crate) fn github_page(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let name = format!("RUSTY-RDC {}", self.updates.version);
        let picture = div().absolute().left(x(10)).top(y(16)).child(logo(32., window));
        if self.glass_open && has_glass() {
            return page()
                .children(self.glass_settings(window, cx))
                .children(self.appearance_group(window, cx));
        }
        page()
            .child(group((2, 4, 250, 58), tr("À propos", "About")))
            .child(picture)
            .child(place((40, 16, 205, 8), text(name, theme::text())))
            .child(place(
                (40, 26, 205, 16),
                text(
                    tr(
                        "Client Bureau à distance libre, écrit en Rust. Projet indépendant, sans lien avec Microsoft.",
                        "A free Remote Desktop client written in Rust. Independent project, not affiliated with \
                         Microsoft.",
                    ),
                    theme::text(),
                ),
            ))
            .child(place((10, 48, 150, 8), self.project_links(window, cx)))
            .child(place(
                (165, 44, 80, 14),
                button(
                    "donate",
                    "&Buy Me a Coffee",
                    false,
                    self.updates.donations,
                    Self::send(cx, || LauncherEvent::Donate),
                    window,
                    cx,
                ),
            ))
            .children((!self.updates.is_add_on).then(|| place((165, 11, 80, 14), self.install_button(window, cx))))
            .child(group((2, 65, 250, 52), tr("Mises à jour", "Updates")))
            .children(self.updates_group(window, cx))
            .children(self.appearance_group(window, cx))
    }

    fn updates_group(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        if self.updates.is_add_on {
            let says = tr(
                "Rusty Files installe les mises à jour de ce module, dans Paramètres > Modules complémentaires.",
                "Rusty Files installs the updates of this add-on, in Settings > Add-ons.",
            );
            return vec![place((10, 80, 235, 24), text(says, theme::text()))];
        }
        let automatic = place(
            (10, 77, 235, 9),
            checkbox(
                "automatic-updates",
                tr(
                    "Installer &automatiquement les mises à jour depuis GitHub",
                    "Install updates from GitHub &automatically",
                ),
                self.updates.automatic,
                true,
                {
                    let this = cx.entity();
                    Rc::new(move |on, _, cx| {
                        this.update(cx, |_, cx| cx.emit(LauncherEvent::AutomaticUpdates(on)));
                    })
                },
                window,
                cx,
            ),
        );
        let button = place((150, 95, 95, 14), self.update_button(window, cx));
        let progress = self.update_progress(window, cx);
        [automatic, button].into_iter().chain(progress).collect()
    }

    fn appearance_group(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let current = theme::appearance();
        // Only Windows draws something behind a window.
        let has_material = cfg!(windows) && current.style == Style::Rusty && !host::is_followed();
        // The look of Rusty Files comes first where there is one.
        let own_styles = usize::from(host::is_present());
        let mut styles: Vec<SharedString> =
            vec!["Original (Rewind)".into(), "Original (Windows)".into(), "Rusty".into()];
        if host::is_present() {
            styles.insert(0, "Rusty Files".into());
        }
        let current_style = STYLES.iter().position(|known| *known == current.style).unwrap_or(0);
        let style = dropdown(
            "style",
            styles,
            if host::is_followed() {
                0
            } else {
                current_style + own_styles
            },
            true,
            Self::change_look(cx, |look, index| {
                let own = index.checked_sub(usize::from(host::is_present()));
                host::follow(own.is_none());
                // What the user had before, without the material of Rusty Files.
                *look = theme::appearance();
                if let Some(own) = own {
                    look.style = STYLES[own];
                }
            }),
            window,
            cx,
        );
        let mut languages: Vec<SharedString> = vec![
            format!(
                "{} ({})",
                if self.updates.is_add_on {
                    "Rusty Files"
                } else if cfg!(windows) {
                    "Windows"
                } else {
                    "Linux"
                },
                i18n::followed().name()
            )
            .into(),
        ];
        languages.extend(Language::all().map(|language| language.name().into()));
        let current_language = Language::all().position(|language| Some(language) == i18n::chosen());
        let language = dropdown(
            "language",
            languages,
            current_language.map_or(0, |index| index + 1),
            true,
            {
                let this = cx.entity();
                Rc::new(move |index: usize, _, cx| {
                    i18n::choose(index.checked_sub(1).and_then(|index| Language::all().nth(index)));
                    this.update(cx, |_, cx| cx.emit(LauncherEvent::LanguageChanged));
                    cx.refresh_windows();
                })
            },
            window,
            cx,
        );
        let materials: Vec<SharedString> = vec![
            "Mica".into(),
            "Mica Alt".into(),
            tr("Acrylique", "Acrylic").into(),
            tr("Solide", "Solid").into(),
            "HyperGlass".into(),
        ];
        let material = dropdown(
            "material",
            materials,
            MATERIALS
                .iter()
                .position(|known| *known == current.material)
                .unwrap_or(0),
            has_material,
            Self::change_look(cx, |look, index| {
                look.material = MATERIALS[index];
                host::try_glass_again();
            }),
            window,
            cx,
        );
        // Nothing shows through a solid window.
        let has_opacity = has_material && current.material != Material::Solid;
        let opacity = slider(
            "opacity",
            10,
            usize::from(current.opacity / 10),
            has_opacity,
            Self::change_look(cx, |look, tenths| look.opacity = tenths as u8 * 10),
            window,
            cx,
        );
        let color = |on: bool| if on { theme::text() } else { theme::disabled_text() };
        let percent = format!("{} %", current.opacity);
        if theme::is_rusty() {
            let percent = text(percent, color(has_opacity)).into_any_element();
            let last = if current.material == Material::Glass {
                self.glass_row(has_material, window, cx)
            } else {
                (tr("Opacité :", "Opacity:"), has_opacity, opacity, Some(percent))
            };
            return setting_rows(
                120,
                75,
                tr("Apparence", "Appearance"),
                [
                    (tr("Style :", "Style:"), true, style, None),
                    (tr("Langue :", "Language:"), true, language, None),
                    (tr("Matière :", "Material:"), has_material, material, None),
                    last,
                ],
            );
        }
        vec![
            group((2, 120, 250, 70), tr("Apparence", "Appearance")),
            place((10, 134, 27, 8), text(tr("Style :", "Style:"), theme::text())),
            place((38, 131, 84, 14), style),
            place((129, 134, 34, 8), text(tr("Langue :", "Language:"), theme::text())),
            place((164, 131, 82, 14), language),
            place(
                (10, 152, 45, 8),
                text(tr("Matière :", "Material:"), color(has_material)),
            ),
            place((58, 149, 100, 14), material),
            place((10, 171, 45, 8), text(tr("Opacité :", "Opacity:"), color(has_opacity))),
            place((54, 167, 150, 19), opacity),
            place((210, 171, 35, 8), text(percent, color(has_opacity))),
        ]
    }

    /// In place of the opacity, which the glass does not have.
    fn glass_row(&self, enabled: bool, window: &mut Window, cx: &mut Context<Self>) -> Row {
        if !host::glass_works() {
            let says = tr(
                "HyperGlass ne marche pas ici. L’acrylique le remplace.",
                "HyperGlass does not work here. Acrylic replaces it.",
            );
            return (says, false, Empty.into_any_element(), None);
        }
        let this = cx.entity();
        let toggle: Handler<()> = Rc::new(move |(), _, cx| {
            this.update(cx, |this, cx| {
                this.glass_open = !this.glass_open;
                cx.notify();
            });
        });
        let name = if self.glass_open {
            tr("&Terminé", "&Done")
        } else {
            tr("Para&mètres...", "&Settings...")
        };
        let control = button("glass", name, false, enabled, toggle, window, cx);
        (tr("HyperGlass :", "HyperGlass:"), enabled, control, None)
    }

    /// The sliders of Rusty Files, with its names and in its order.
    fn glass_settings(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let values = theme::appearance().glass_values();
        let mut row = |index: usize, id: &'static str, name: &'static str, change: fn(&mut Appearance, usize)| -> Row {
            let value = values[index];
            let control = slider(id, 100, value.into(), true, Self::change_look(cx, change), window, cx);
            let percent = text(format!("{value} %"), theme::text()).into_any_element();
            (name, true, control, Some(percent))
        };
        let rows = [
            row(0, "frost", tr("Givre :", "Frost:"), |look, value| {
                look.glass.frost = value as u8;
            }),
            row(1, "tint", tr("Teinte :", "Tint:"), |look, value| {
                look.glass.tint = value as u8;
            }),
            row(
                2,
                "refraction",
                tr("Réfraction des bords :", "Edge refraction:"),
                |look, value| look.glass.refraction = value as u8,
            ),
            row(
                3,
                "saturation",
                tr("Saturation des couleurs :", "Color saturation:"),
                |look, value| look.glass.saturation = value as u8,
            ),
            row(
                4,
                "surface",
                tr("Voile de surface :", "Surface wash:"),
                |look, value| look.surface = value as u8,
            ),
        ];
        let reset = button(
            "glass-reset",
            tr("&Valeurs par défaut", "&Reset to defaults"),
            false,
            values != Appearance::DEFAULT.glass_values(),
            {
                let change = Self::change_look(cx, |look, _| {
                    look.set_glass_values(Appearance::DEFAULT.glass_values());
                });
                Rc::new(move |(), window, cx| change(0, window, cx))
            },
            window,
            cx,
        );
        let mut card = setting_rows(4, 112, "HyperGlass", rows);
        card.push(place((137, 99, 110, 14), reset));
        card
    }

    fn change_look(cx: &Context<Self>, change: fn(&mut Appearance, usize)) -> Handler<usize> {
        let this = cx.entity();
        Rc::new(move |index, window, cx| {
            this.update(cx, |this, cx| {
                let mut look = theme::appearance();
                change(&mut look, index);
                this.set_appearance(look, window, cx);
            });
        })
    }

    fn project_links(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        text_with_links(
            "project-links",
            tr(
                "[Code]  -  [Signaler un problème]  -  [Journaux]",
                "[Code]  -  [Report a problem]  -  [Logs]",
            ),
            Rc::new(move |link, _, cx| {
                this.update(cx, |_, cx| {
                    cx.emit(match link {
                        0 => LauncherEvent::OpenProject,
                        1 => LauncherEvent::ReportProblem,
                        _ => LauncherEvent::OpenLogs,
                    });
                });
            }),
            window,
            cx,
        )
    }

    /// The state in words, and a bar while something goes on.
    fn update_progress(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Div> {
        let status = text(self.update_status(), theme::text());
        let (share, detail) = match &self.updates.state {
            UpdateState::Checking => (None, None),
            UpdateState::Downloading { received, total, .. } => {
                let share = total
                    .filter(|total| *total > 0)
                    .map(|total| *received as f32 / total as f32);
                (share, amount(*received, *total))
            }
            _ => return vec![place((10, 90, 137, 24), status)],
        };
        let detail = detail.map(|detail| place((10, 106, 137, 8), text(detail, theme::disabled_text())));
        let bar = progress_bar("update-progress", share, window, cx);
        [place((10, 90, 137, 8), status), place((10, 101, 132, 4), bar)]
            .into_iter()
            .chain(detail)
            .collect()
    }

    fn update_status(&self) -> SharedString {
        let with = |french, english, version: &SharedString| tr(french, english).replace("{}", version).into();
        match &self.updates.state {
            UpdateState::Unknown => tr(
                "Aucune recherche de mise à jour n’a encore été faite.",
                "Updates have not been checked yet.",
            )
            .into(),
            UpdateState::Checking => tr("Recherche de mises à jour...", "Checking for updates...").into(),
            UpdateState::Latest => tr("Vous avez la dernière version.", "You have the latest version.").into(),
            UpdateState::Available(version) => {
                with("La version {} est disponible.", "Version {} is available.", version)
            }
            UpdateState::Downloading {
                version,
                received,
                total,
            } if Some(*received) == *total => {
                with("Installation de la version {}...", "Installing version {}...", version)
            }
            UpdateState::Downloading { version, .. } => with(
                "Téléchargement de la version {}...",
                "Downloading version {}...",
                version,
            ),
            UpdateState::Ready(version) => with(
                "La version {} est installée. Elle démarrera au prochain lancement.",
                "Version {} is installed. It will run at the next start.",
                version,
            ),
            UpdateState::CheckFailed => tr(
                "GitHub n’a pas pu être consulté. Vérifiez votre connexion à Internet.",
                "GitHub could not be reached. Check your Internet connection.",
            )
            .into(),
            UpdateState::InstallFailed(version) => with(
                "La version {} n’a pas pu être installée. Vous pouvez la télécharger vous-même.",
                "Version {} could not be installed. You can download it yourself.",
                version,
            ),
        }
    }

    fn install_button(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (label, event): (_, fn() -> LauncherEvent) = if self.updates.installed {
            (tr("Associer les .&rdp...", "Open .&rdp files..."), || {
                LauncherEvent::ChooseDefault
            })
        } else {
            (tr("&Installer...", "&Install..."), || LauncherEvent::Install)
        };
        button("install", label, false, true, Self::send(cx, event), window, cx)
    }

    fn update_button(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (label, enabled, event): (_, _, fn() -> LauncherEvent) = match self.updates.state {
            UpdateState::Available(_) | UpdateState::InstallFailed(_) => {
                (tr("&Télécharger...", "&Download..."), true, || {
                    LauncherEvent::OpenRelease
                })
            }
            UpdateState::Ready(_) => (tr("&Redémarrer maintenant", "&Restart now"), true, || {
                LauncherEvent::Restart
            }),
            UpdateState::Checking | UpdateState::Downloading { .. } => {
                (tr("&Rechercher maintenant", "Check &now"), false, || {
                    LauncherEvent::CheckForUpdates
                })
            }
            UpdateState::Unknown | UpdateState::Latest | UpdateState::CheckFailed => {
                (tr("&Rechercher maintenant", "Check &now"), true, || {
                    LauncherEvent::CheckForUpdates
                })
            }
        };
        button("update", label, false, enabled, Self::send(cx, event), window, cx)
    }
}

/// Its name, whether it can be changed, the control, and what stands before it.
type Row = (&'static str, bool, AnyElement, Option<AnyElement>);

/// The sliders of HyperGlass are for our own style: with the look of Rusty Files, they are in its settings.
fn has_glass() -> bool {
    let look = theme::appearance();
    look.style == Style::Rusty && look.material == Material::Glass && host::glass_works() && !host::is_followed()
}

/// A card of the Rusty style, as the settings of Rusty Files: a line for each, its control at the right end.
fn setting_rows<const N: usize>(top: i32, height: i32, title: &str, rows: [Row; N]) -> Vec<Div> {
    const TITLE: f32 = 15.;
    const ROW: f32 = 26.;
    let (left, right) = (x(8), x(8));
    let lines = rows
        .into_iter()
        .enumerate()
        .map(|(index, (name, enabled, control, before))| {
            let color = if enabled { theme::text() } else { theme::disabled_text() };
            let middle = (theme::dp(ROW) - theme::line_height()) / 2.;
            div()
                .absolute()
                .top(theme::dp(TITLE + ROW * index as f32))
                .left(px(1.))
                .right(px(1.))
                .h(theme::dp(ROW))
                .border_t_1()
                .border_color(theme::border())
                .child(div().absolute().left(left).top(middle).child(text(name, color)))
                .children(before.map(|before| div().absolute().right(x(121)).top(middle).child(before)))
                .child(
                    div()
                        .absolute()
                        .right(right)
                        .top(theme::dp(2.5))
                        .w(x(110))
                        .child(control),
                )
        });
    vec![
        group((2, top, 250, height), title),
        place((2, top, 250, height), div().relative().size_full().children(lines)),
    ]
}

/// `12,4 / 38,0 Mo  -  33 %`. Nothing before the first byte.
fn amount(received: u64, total: Option<u64>) -> Option<String> {
    let megabytes = |bytes: u64| decimal(format!("{:.1}", bytes as f64 / 1e6));
    let unit = tr("Mo", "MB");
    match total {
        _ if received == 0 => None,
        Some(total) if total > 0 => {
            let percent = (received.min(total) as f64 / total as f64 * 100.) as u32;
            Some(format!(
                "{} / {} {unit}  -  {percent} %",
                megabytes(received),
                megabytes(total)
            ))
        }
        _ => Some(format!("{} {unit}", megabytes(received))),
    }
}

#[cfg(test)]
mod tests {
    use super::amount;

    #[test]
    fn the_amount_is_readable() {
        ui_kit::i18n::set_french(true);
        assert_eq!(amount(0, Some(38_000_000)), None);
        assert_eq!(
            amount(12_400_000, Some(38_000_000)).as_deref(),
            Some("12,4 / 38,0 Mo  -  32 %")
        );
        assert_eq!(amount(2_000_000, None).as_deref(), Some("2,0 Mo"));
    }
}

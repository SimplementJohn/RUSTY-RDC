use gpui_kit::*;
use ui_kit::{fonts, i18n::tr, icon::logo, theme};

/// The banner and the grooved line under it.
pub const HEIGHT: f32 = 72.;

pub fn banner(window: &Window) -> impl IntoElement {
    // The Rusty style shows the material of the window here.
    let (gradient, groove) = if theme::is_rusty() {
        (Vec::new(), Vec::new())
    } else {
        (theme::banner_rows().to_vec(), theme::banner_groove().to_vec())
    };
    let gradient = gradient.windows(2).map(|pair| {
        let ((top, from), (bottom, to)) = (pair[0], pair[1]);
        let color = linear_gradient(180., linear_color_stop(from, 0.), linear_color_stop(to, 1.));
        div().w_full().h(theme::dp(bottom - top)).bg(color)
    });
    let title = |left: f32, top: f32, size: f32, text: &'static str| {
        div()
            .absolute()
            .left(theme::dp(left))
            .top(theme::dp(top))
            .line_height(theme::dp(29.))
            .text_size(theme::dp(size))
            .text_color(theme::banner_title())
            .whitespace_nowrap()
            .child(text)
    };
    div()
        .relative()
        .w_full()
        .h(theme::dp(HEIGHT))
        .font_family(if theme::is_rusty() {
            theme::heading_font()
        } else if cfg!(windows) {
            "Tahoma"
        } else {
            fonts::TEXT
        })
        .children(gradient)
        .children(
            groove
                .into_iter()
                .map(|color| div().w_full().h(theme::dp(1.)).bg(color)),
        )
        .child(
            div()
                .absolute()
                .left(theme::dp(16.))
                .top(theme::dp(8.))
                .child(logo(48., window)),
        )
        .child(title(76., 6., 20., tr("Connexion Bureau", "Remote Desktop")))
        .child(title(75.5, 27., 23.7, tr("A distance", "Connection")).font_weight(FontWeight::BOLD))
}

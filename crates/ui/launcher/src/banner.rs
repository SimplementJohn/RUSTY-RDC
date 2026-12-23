use gpui_kit::*;
use ui_kit::{i18n::tr, icon::logo, theme};

/// The banner and the grooved line under it.
pub const HEIGHT: f32 = 72.;

pub fn banner(window: &Window) -> impl IntoElement {
    let gradient = theme::banner_rows();
    let gradient = gradient.windows(2).map(|pair| {
        let ((top, from), (bottom, to)) = (pair[0], pair[1]);
        let color = linear_gradient(180., linear_color_stop(rgb(from), 0.), linear_color_stop(rgb(to), 1.));
        div().w_full().h(px(bottom - top)).bg(color)
    });
    let title = |left: f32, top: f32, size: f32, text: &'static str| {
        div()
            .absolute()
            .left(px(left))
            .top(px(top))
            .line_height(px(29.))
            .text_size(px(size))
            .text_color(theme::banner_title())
            .whitespace_nowrap()
            .child(text)
    };
    div()
        .relative()
        .w_full()
        .h(px(HEIGHT))
        .font_family("Tahoma")
        .children(gradient)
        .children(theme::banner_groove().map(|color| div().w_full().h(px(1.)).bg(rgb(color))))
        .child(div().absolute().left(px(16.)).top(px(8.)).child(logo(48., window)))
        .child(title(76., 6., 20., tr("Connexion Bureau", "Remote Desktop")))
        .child(title(75.5, 27., 23.7, tr("A distance", "Connection")).font_weight(FontWeight::BOLD))
}

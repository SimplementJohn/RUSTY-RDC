use gpui_kit::*;
use ui_kit::{i18n::tr, icon::icon, theme};
use win::icons::Icon;

/// The banner and the grooved line under it.
pub const HEIGHT: f32 = 72.;

/// The gradient, measured: rows and their colours.
const STOPS: [(f32, u32); 8] = [
    (0., 0xdce6f4),
    (10., 0xe0e9f5),
    (20., 0xe6edf7),
    (32., 0xeef3f9),
    (44., 0xf5f8fb),
    (55., 0xf9fcfc),
    (61., 0xfafcfc),
    (67., 0xf4f8fb),
];
const GROOVE: [u32; 5] = [0xe1e1e1, 0xf5f5f5, 0xd7d7d7, 0xd1d1d1, 0xe5e5e5];

pub fn banner(window: &Window) -> impl IntoElement {
    let gradient = STOPS.windows(2).map(|pair| {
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
        .children(GROOVE.map(|color| div().w_full().h(px(1.)).bg(rgb(color))))
        .child(
            div()
                .absolute()
                .left(px(16.))
                .top(px(8.))
                .child(icon(Icon::App, 48., window)),
        )
        .child(title(76., 6., 20., tr("Connexion Bureau", "Remote Desktop")))
        .child(title(75.5, 27., 23.7, tr("A distance", "Connection")).font_weight(FontWeight::BOLD))
}

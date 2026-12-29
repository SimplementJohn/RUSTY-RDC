//! Win32 dialog units, so that the pages use the coordinates of the mstsc dialogs as they are.

use gpui_kit::*;
use ui_kit::theme;

/// One horizontal unit is 6/4 of a pixel with this font.
pub fn x(units: i32) -> Pixels {
    theme::dp(((units * 6 + 2).div_euclid(4)) as f32)
}

/// One vertical unit is 13/8 of a pixel.
pub fn y(units: i32) -> Pixels {
    theme::dp(((units * 13 + 4).div_euclid(8)) as f32)
}

/// Puts `child` at `(left, top, width, height)` in its parent, in dialog units.
pub fn place((left, top, width, height): (i32, i32, i32, i32), child: impl IntoElement) -> Div {
    div()
        .absolute()
        .left(x(left))
        .top(y(top))
        .w(x(width))
        .h(y(height))
        .child(child)
}

/// Buttons side by side, against the right edge of `(left, top, width, height)`. Each is as wide as those of mstsc, unless
/// its label needs more: then the others give way.
pub fn button_row<const N: usize>(
    (left, top, width, height): (i32, i32, i32, i32),
    buttons: [(Pixels, AnyElement); N],
) -> Div {
    let usual = x(65);
    place(
        (left, top, width, height),
        div()
            .size_full()
            .flex()
            .justify_end()
            .gap(x(4))
            .children(buttons.map(|(needed, button)| {
                div()
                    .h_full()
                    .flex_basis(usual.max(needed))
                    .flex_shrink(1.)
                    .min_w(needed)
                    .child(button)
            })),
    )
}

#[cfg(test)]
mod tests {
    use super::{x, y};
    use ui_kit::theme::dp;

    /// `MulDiv`, which Windows uses here, rounds halves up.
    #[test]
    fn rounds_as_windows() {
        assert_eq!((x(43), x(2), y(4), y(51)), (dp(65.), dp(3.), dp(7.), dp(83.)));
    }
}

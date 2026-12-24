use std::time::{Duration, Instant};

use gpui_kit::*;

use crate::theme;

/// Width of the moving part when the end is not known, as a share of the bar.
const PART: f32 = 0.3;
/// The bar covers about two thirds of what is left in this time.
const CATCH_UP: f32 = 0.15;
/// What is left to catch up is no longer visible.
const NEAR: f32 = 0.001;

struct Shown {
    share: f32,
    at: Instant,
}

/// A thin bar. `share`: from 0 to 1, or `None` while the end is not known. It glides to each new value, and moves on
/// its own meanwhile, unless the user turned the animations of Windows off.
pub fn progress_bar(id: &'static str, share: Option<f32>, window: &mut Window, cx: &mut App) -> AnyElement {
    let animated = win::window::has_animations();
    let radius = theme::progress_radius();
    let bar = div()
        .id(id)
        .relative()
        .w_full()
        .h(theme::dp(4.))
        .overflow_hidden()
        .rounded(radius)
        .bg(theme::border());
    let part = div().absolute().top_0().bottom_0().rounded(radius).bg(theme::accent());
    let Some(share) = share else {
        if !animated {
            return bar.into_any_element();
        }
        let part = part.w(relative(PART)).with_animation(
            "moving",
            Animation::new(Duration::from_millis(1400))
                .repeat()
                .with_easing(ease_in_out),
            |part, progress| part.left(relative(progress * (1. + PART) - PART)),
        );
        return bar.child(part).into_any_element();
    };
    let share = share.clamp(0., 1.);
    let state = window.use_keyed_state((id, 0usize), cx, |_, _| Shown {
        share: 0.,
        at: Instant::now(),
    });
    let shown = state.update(cx, |state, _| {
        let now = Instant::now();
        let elapsed = now.duration_since(state.at).as_secs_f32();
        state.at = now;
        state.share = if animated {
            glide(state.share, share, elapsed)
        } else {
            share
        };
        state.share
    });
    if shown != share {
        window.request_animation_frame();
    }
    // A light that runs along the filled part: a slow download is not a frozen one.
    let light = animated.then(|| {
        let half = |from, to| div().h_full().w(relative(0.5)).bg(theme::progress_light(from, to));
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .w(theme::dp(60.))
            .flex()
            .child(half(false, true))
            .child(half(true, false))
            .with_animation(
                "light",
                Animation::new(Duration::from_millis(1600)).repeat(),
                |light, progress| light.left(relative(progress * 1.6 - 0.5)),
            )
    });
    bar.child(part.left_0().w(relative(shown)).overflow_hidden().children(light))
        .into_any_element()
}

/// Never backwards: a new download starts at once.
fn glide(from: f32, to: f32, elapsed: f32) -> f32 {
    if to - from < NEAR {
        return to;
    }
    // After a pause of the drawing, no jump.
    from + (to - from) * (1. - (-elapsed.min(0.05) / CATCH_UP).exp())
}

#[cfg(test)]
mod tests {
    use super::glide;

    #[test]
    fn the_bar_glides_and_arrives() {
        let mut shown = 0.;
        for _ in 0..200 {
            let next = glide(shown, 0.8, 1. / 60.);
            assert!(next >= shown && next - shown < 0.1 && next <= 0.8);
            shown = next;
        }
        assert_eq!(shown, 0.8);
        assert_eq!(glide(0.8, 0., 1.), 0.);
    }
}

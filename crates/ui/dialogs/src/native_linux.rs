use win::{foreground, window};

pub fn focus(hwnd: isize) {
    // `bring` also shows a hidden window. The main window hides when a session opens, before the focus comes back to it
    // from the progress dialog: it must stay hidden.
    if window::is_shown(hwnd) {
        foreground::bring(hwnd);
    }
}

/// Shows a new, hidden window over the middle of `owner`, with this client size in logical pixels.
pub fn show_over(dialog: isize, owner: isize, width: f32, height: f32) {
    window::set_app_icon(dialog);
    window::show_disabled_maximize(dialog);
    window::set_owner(dialog, owner, true);
    // One scale for every monitor.
    let scale = win::monitors::all()
        .first()
        .map_or(1., |monitor| monitor.scale as f32 / 100.);
    let size = ((width * scale).round() as u32, (height * scale).round() as u32);
    window::place_over(dialog, size, Some(owner));
    window::set_visible(dialog, true);
    foreground::bring(dialog);
}

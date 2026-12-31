//! The text that was selected last, for the middle button of the mouse. It is not the clipboard, which stays as it is.

use gpui_kit::App;

#[cfg(target_os = "linux")]
use gpui_kit::ClipboardItem;

/// Windows has no such place: it is kept here, for every terminal of this program.
#[cfg(not(target_os = "linux"))]
struct Selected(String);

#[cfg(not(target_os = "linux"))]
impl gpui_kit::Global for Selected {}

/// A click that selects nothing leaves the last one there.
pub fn keep(text: Option<String>, cx: &mut App) {
    let Some(text) = text else { return };
    #[cfg(target_os = "linux")]
    cx.write_to_primary(ClipboardItem::new_string(text));
    #[cfg(not(target_os = "linux"))]
    cx.set_global(Selected(text));
}

/// On Linux also from other programs.
pub fn last(cx: &App) -> Option<String> {
    #[cfg(target_os = "linux")]
    let text = cx.read_from_primary().and_then(|item| item.text());
    #[cfg(not(target_os = "linux"))]
    let text = cx.try_global::<Selected>().map(|selected| selected.0.clone());
    text.filter(|text| !text.is_empty())
}

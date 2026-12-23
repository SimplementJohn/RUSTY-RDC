//! Common file dialogs. They block: call them off the UI thread, with the owner's handle.

use std::path::{Path, PathBuf};

/// `None` when cancelled.
pub fn open_rdp(_owner: isize, _title: &str) -> Option<PathBuf> {
    todo!()
}

pub fn save_rdp(_owner: isize, _title: &str, _suggested: Option<&Path>) -> Option<PathBuf> {
    todo!()
}

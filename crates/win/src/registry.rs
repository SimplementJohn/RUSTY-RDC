//! mstsc's history, read-only: nothing here writes to its keys.

/// Most recent first (`HKCU\Software\Microsoft\Terminal Server Client\Default`, `MRU0`...).
pub fn recent_servers() -> Vec<String> {
    todo!()
}

/// `UsernameHint` of a server.
pub fn username_hint(_host: &str) -> Option<String> {
    todo!()
}

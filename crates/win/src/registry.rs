//! mstsc's history, read-only: nothing here writes to its keys.

use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{
            HKEY_CURRENT_USER, REG_ROUTINE_FLAGS, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
        },
    },
    core::HSTRING,
};

const MSTSC: &str = r"Software\Microsoft\Terminal Server Client";

/// Most recent first (`HKCU\Software\Microsoft\Terminal Server Client\Default`, `MRU0`...).
pub fn recent_servers() -> Vec<String> {
    recent_servers_in(MSTSC)
}

/// `UsernameHint` of a server.
pub fn username_hint(host: &str) -> Option<String> {
    username_hint_in(MSTSC, host)
}

fn recent_servers_in(root: &str) -> Vec<String> {
    let key = format!(r"{root}\Default");
    // mstsc keeps ten.
    (0..10)
        .filter_map(|index| string(&key, &format!("MRU{index}")))
        .filter(|server| !server.is_empty())
        .collect()
}

fn username_hint_in(root: &str, host: &str) -> Option<String> {
    // A backslash would walk into another key.
    if host.is_empty() || host.contains('\\') {
        return None;
    }
    let read = |name: &str| string(&format!(r"{root}\Servers\{name}"), "UsernameHint").filter(|user| !user.is_empty());
    read(host).or_else(|| read(without_port(host)?))
}

/// The name in `name:port` or `[ipv6]:port`.
fn without_port(host: &str) -> Option<&str> {
    let (name, port) = host.rsplit_once(':')?;
    let is_port = !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit());
    let is_whole_name = !name.is_empty() && (!name.contains(':') || name.ends_with(']'));
    (is_port && is_whole_name).then_some(name)
}

/// A text of the current user.
pub(crate) fn string(key: &str, value: &str) -> Option<String> {
    let bytes = read(key, value, RRF_RT_REG_SZ)?;
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| u16::from_le_bytes(pair))
        .take_while(|&unit| unit != 0)
        .collect();
    Some(String::from_utf16_lossy(&units))
}

/// A DWORD of the current user.
pub(crate) fn dword(key: &str, value: &str) -> Option<u32> {
    let bytes = read(key, value, RRF_RT_REG_DWORD)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

/// Bytes of the current user.
pub(crate) fn binary(key: &str, value: &str) -> Option<Vec<u8>> {
    read(key, value, RRF_RT_REG_BINARY)
}

/// `None` when the key or value is missing, or has another type.
fn read(key: &str, value: &str, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let (key, value) = (HSTRING::from(key), HSTRING::from(value));
    let mut length = 0;
    // SAFETY: without a buffer, only the length is written.
    let status = unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, &value, kind, None, None, Some(&mut length)) };
    if status != ERROR_SUCCESS {
        return None;
    }
    let mut bytes = vec![0u8; length as usize];
    // SAFETY: `length` is the size of `bytes`. A value that grew since fails with ERROR_MORE_DATA.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &key,
            &value,
            kind,
            None,
            Some(bytes.as_mut_ptr().cast()),
            Some(&mut length),
        )
    };
    bytes.truncate(length as usize);
    (status == ERROR_SUCCESS).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Registry::{REG_DWORD, REG_SZ, REG_VALUE_TYPE, RegDeleteTreeW, RegSetKeyValueW};

    use super::*;

    /// A private key, removed on drop even when the test fails.
    struct TestKey(String);

    impl TestKey {
        fn new(name: &str) -> Self {
            Self(format!(r"Software\RustyRDC-test-{}-{name}", std::process::id()))
        }

        fn set(&self, key: &str, value: &str, kind: REG_VALUE_TYPE, data: &[u8]) {
            let key = HSTRING::from(format!(r"{}\{key}", self.0));
            // SAFETY: `data` is valid for its length.
            let status = unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    &key,
                    &HSTRING::from(value),
                    kind.0,
                    Some(data.as_ptr().cast()),
                    data.len() as u32,
                )
            };
            assert_eq!(status, ERROR_SUCCESS);
        }

        fn set_string(&self, key: &str, value: &str, text: &str) {
            let bytes: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            self.set(key, value, REG_SZ, &bytes);
        }
    }

    impl Drop for TestKey {
        fn drop(&mut self) {
            // SAFETY: deletes only this test's own key.
            _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(self.0.as_str())) };
        }
    }

    #[test]
    fn recent_servers_keep_their_order_and_skip_bad_values() {
        let key = TestKey::new("recent");
        key.set_string("Default", "MRU1", "second.example");
        key.set_string("Default", "MRU0", "premier-é.example");
        key.set_string("Default", "MRU2", "");
        key.set("Default", "MRU3", REG_DWORD, &7u32.to_le_bytes());
        key.set_string("Default", "MRU4", "192.0.2.4:3390");
        assert_eq!(
            recent_servers_in(&key.0),
            ["premier-é.example", "second.example", "192.0.2.4:3390"]
        );
    }

    #[test]
    fn missing_keys_are_empty() {
        let key = TestKey::new("missing");
        assert!(recent_servers_in(&key.0).is_empty());
        assert_eq!(username_hint_in(&key.0, "server.example"), None);
    }

    #[test]
    fn hint_ignores_the_port_and_case_but_not_the_path() {
        let key = TestKey::new("hint");
        key.set_string(r"Servers\server.example", "UsernameHint", r"EXAMPLE\user");
        let hint = |host| username_hint_in(&key.0, host);
        assert_eq!(hint("server.example").as_deref(), Some(r"EXAMPLE\user"));
        assert_eq!(hint("SERVER.example:3390").as_deref(), Some(r"EXAMPLE\user"));
        assert_eq!(hint("other.example"), None);
        assert_eq!(hint(r"x\..\server.example"), None);
        assert_eq!(hint(""), None);
    }

    #[test]
    fn port_is_told_from_ipv6() {
        assert_eq!(without_port("server.example:3390"), Some("server.example"));
        assert_eq!(without_port("[2001:db8::1]:3390"), Some("[2001:db8::1]"));
        assert_eq!(without_port("2001:db8::1"), None);
        assert_eq!(without_port("server.example"), None);
    }

    #[test]
    fn dword_checks_the_type() {
        let key = TestKey::new("dword");
        key.set("Values", "Number", REG_DWORD, &1u32.to_le_bytes());
        key.set_string("Values", "Text", "1");
        let path = format!(r"{}\Values", key.0);
        assert_eq!(dword(&path, "Number"), Some(1));
        assert_eq!(dword(&path, "Text"), None);
    }
}

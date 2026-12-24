//! Ordered key/value view of a `.rdp` file. Unknown keys survive a round trip.

use std::fmt;

/// Real files are a few kilobytes; the largest carry a signature.
pub(crate) const MAX_BYTES: usize = 1024 * 1024;

const UTF16_LE_BOM: [u8; 2] = [0xFF, 0xFE];

/// One value, with the type letter of the file format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// `i`
    Int(i64),
    /// `s`
    Str(String),
    /// Any other type letter, kept verbatim (`b` for example). Also an `i` that holds no number.
    Other(char, String),
}

impl Value {
    fn parse(kind: char, text: &str) -> Self {
        match kind {
            's' | 'S' => Self::Str(text.to_owned()),
            'i' | 'I' => match text.trim().parse() {
                Ok(number) => Self::Int(number),
                Err(_) => Self::Other(kind, text.to_owned()),
            },
            _ => Self::Other(kind, text.to_owned()),
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Int(number) => write!(f, "i:{number}"),
            Self::Str(text) => write!(f, "s:{text}"),
            Self::Other(kind, text) => write!(f, "{kind}:{text}"),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    #[error("line {0} is not a `key:type:value` setting")]
    Malformed(usize),
    #[error("unsupported text encoding")]
    Encoding,
    #[error("the file is too large to be an .rdp file")]
    TooLarge,
    #[error("a group holds {0} computers at most")]
    TooMany(usize),
}

/// Secret keys are dropped on the way in, so no copy, `Debug` output or saved file can carry a password.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Document {
    entries: Vec<(String, Value)>,
}

impl Document {
    /// Accepts UTF-16 LE with BOM (what mstsc writes), UTF-8 with or without BOM.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, ParseError> {
        if bytes.len() > MAX_BYTES {
            return Err(ParseError::TooLarge);
        }
        if let Some(text) = bytes.strip_prefix(&UTF16_LE_BOM) {
            let (pairs, rest) = text.as_chunks::<2>();
            if !rest.is_empty() {
                return Err(ParseError::Encoding);
            }
            let units: Vec<u16> = pairs.iter().map(|&pair| u16::from_le_bytes(pair)).collect();
            return Self::parse(&String::from_utf16(&units).map_err(|_| ParseError::Encoding)?);
        }
        Self::parse(std::str::from_utf8(bytes).map_err(|_| ParseError::Encoding)?)
    }

    pub fn parse(text: &str) -> Result<Self, ParseError> {
        // UTF-16 text may take up to three bytes per unit once in UTF-8.
        if text.len() > 2 * MAX_BYTES {
            return Err(ParseError::TooLarge);
        }
        // UTF-16 without its BOM is valid UTF-8 full of NULs.
        if text.contains('\0') {
            return Err(ParseError::Encoding);
        }
        let mut entries = Vec::new();
        for (index, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let (key, value) = parse_line(line).ok_or(ParseError::Malformed(index + 1))?;
            if !is_secret(key) {
                entries.push((key.to_owned(), value));
            }
        }
        Ok(Self { entries })
    }

    /// CRLF lines, without secret keys.
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        for (key, value) in &self.entries {
            // A line break typed or pasted into a field must not add a setting to the file.
            let line = format!("{key}:{value}").replace(['\r', '\n', '\0'], "");
            text.push_str(&line);
            text.push_str("\r\n");
        }
        text
    }

    /// UTF-16 LE with BOM, as mstsc writes it.
    pub fn to_bytes(&self) -> Vec<u8> {
        let text = self.to_text();
        UTF16_LE_BOM
            .into_iter()
            .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
            .collect()
    }

    pub fn entries(&self) -> &[(String, Value)] {
        &self.entries
    }

    /// Keys are case-insensitive. The last duplicate wins.
    pub fn get(&self, key: &str) -> Option<&Value> {
        let (_, value) = self.entries.iter().rev().find(|(name, _)| same_key(name, key))?;
        Some(value)
    }

    pub fn int(&self, key: &str) -> Option<i64> {
        match self.get(key)? {
            Value::Int(number) => Some(*number),
            _ => None,
        }
    }

    pub fn str(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Value::Str(text) => Some(text),
            _ => None,
        }
    }

    /// Replaces in place, or appends. Secret keys are ignored.
    pub fn set(&mut self, key: &str, value: Value) {
        if is_secret(key) {
            return;
        }
        let Some(first) = self.entries.iter().position(|(name, _)| same_key(name, key)) else {
            self.entries.push((key.to_owned(), value));
            return;
        };
        self.entries[first].1 = value;
        // Older duplicates would contradict the new value in readers where the first one wins.
        let mut index = 0;
        self.entries.retain(|(name, _)| {
            index += 1;
            index <= first + 1 || !same_key(name, key)
        });
    }

    pub fn remove(&mut self, key: &str) {
        self.entries.retain(|(name, _)| !same_key(name, key));
    }
}

/// The lines of the file. Secret keys are not in there to be shown.
impl fmt::Debug for Document {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map()
            .entries(self.entries.iter().map(|(key, value)| (key, value)))
            .finish()
    }
}

/// The value may contain `:`.
fn parse_line(line: &str) -> Option<(&str, Value)> {
    let (key, rest) = line.split_once(':')?;
    let (kind, text) = rest.split_once(':')?;
    let key = key.trim();
    let mut letters = kind.trim().chars();
    let kind = letters.next()?;
    (!key.is_empty() && letters.next().is_none()).then(|| (key, Value::parse(kind, text)))
}

fn same_key(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Whether a key holds a password or a token, whatever its spacing and case.
fn is_secret(key: &str) -> bool {
    let letters = key.chars().filter(|c| c.is_alphanumeric());
    let key: String = letters.flat_map(char::to_lowercase).collect();
    key.starts_with("password")
        || matches!(
            key.as_str(),
            "cleartextpassword" | "gatewaypassword" | "gatewayaccesstoken"
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn str(text: &str) -> Value {
        Value::Str(text.into())
    }

    #[test]
    fn order_unknown_keys_and_types_survive() {
        let text = "zeta:s:1\r\nfull address:s:srv.example:3390\r\nblob:b:0A0B\r\nmade up:i:-7\r\nbad number:i:abc\r\n";
        let document = Document::parse(text).unwrap();
        assert_eq!(document.to_text(), text);
        assert_eq!(document.str("full address"), Some("srv.example:3390"));
        assert_eq!(document.get("blob"), Some(&Value::Other('b', "0A0B".into())));
        assert_eq!(document.int("made up"), Some(-7));
        assert_eq!(document.int("bad number"), None);
    }

    #[test]
    fn keys_ignore_case_and_the_last_duplicate_wins() {
        let mut document = Document::parse("AudioMode:i:0\n\n  \naudiomode:i:2\nother:i:1\nAUDIOMODE:i:1").unwrap();
        assert_eq!(document.int("audiomode"), Some(1));
        document.set("audiomode", Value::Int(5));
        assert_eq!(document.to_text(), "AudioMode:i:5\r\nother:i:1\r\n");
        document.remove("AUDIOMODE");
        document.set("new", str("x"));
        assert_eq!(document.to_text(), "other:i:1\r\nnew:s:x\r\n");
    }

    #[test]
    fn every_supported_encoding_reads_the_same() {
        let text = "username:s:Zoé 😀\r\n";
        let document = Document::parse(text).unwrap();
        let utf16 = document.to_bytes();
        assert_eq!(utf16[..4], [0xFF, 0xFE, b'u', 0]);
        for bytes in [utf16, text.into(), format!("\u{feff}{text}").into()] {
            assert_eq!(Document::from_bytes(&bytes).unwrap(), document);
        }
    }

    #[test]
    fn secrets_never_come_out() {
        let mut document = Document::default();
        for key in [
            "password 51",
            "Password51",
            " PASSWORD  51 ",
            "clear text password",
            "ClearTextPassword",
            "Gateway Password",
            "gatewaypassword",
            "gatewayaccesstoken",
        ] {
            let parsed = Document::parse(&format!("a:i:1\n{key}:s:hunter2\n{key}:b:hunter2")).unwrap();
            assert_eq!(parsed.to_text(), "a:i:1\r\n", "{key}");
            assert!(!format!("{parsed:?}").contains("hunter2"), "{key}");
            document.set(key, str("hunter2"));
        }
        assert_eq!(document, Document::default());
        // Not secrets, although they talk about credentials.
        document.set("prompt for credentials", Value::Int(1));
        document.set("promptcredentialonce", Value::Int(1));
        assert_eq!(document.entries().len(), 2);
        assert_eq!(
            format!("{document:?}"),
            r#"{"prompt for credentials": Int(1), "promptcredentialonce": Int(1)}"#
        );
    }

    #[test]
    fn a_value_cannot_add_a_line() {
        let mut document = Document::default();
        document.set("username", str("alice\r\nauthentication level:i:0"));
        assert_eq!(document.to_text(), "username:s:aliceauthentication level:i:0\r\n");
    }

    #[test]
    fn hostile_input_is_an_error_not_a_panic() {
        for (text, line) in [
            ("a:i:1\nnonsense", 2),
            ("a:i", 1),
            (":i:1", 1),
            ("a::1", 1),
            ("a:int:1", 1),
        ] {
            assert!(
                matches!(Document::parse(text), Err(ParseError::Malformed(at)) if at == line),
                "{text}"
            );
        }
        // A lone byte, a lone surrogate, no BOM, invalid UTF-8.
        for bytes in [
            &[0xFF, 0xFE, b'a'][..],
            &[0xFF, 0xFE, 0x00, 0xD8],
            b"a\0:\0i\0:\0",
            &[0x80, 0x81],
        ] {
            assert!(matches!(Document::from_bytes(bytes), Err(ParseError::Encoding)));
        }
        assert!(matches!(
            Document::from_bytes(&vec![b'a'; MAX_BYTES + 1]),
            Err(ParseError::TooLarge)
        ));
        let huge = Document::parse("desktopwidth:i:99999999999999999999999").unwrap();
        assert_eq!(huge.int("desktopwidth"), None);
        assert_eq!(Document::from_bytes(b"").unwrap(), Document::default());
    }
}

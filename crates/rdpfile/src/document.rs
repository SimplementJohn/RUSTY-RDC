//! Ordered key/value view of a `.rdp` file. Unknown keys survive a round trip.

/// One value, with the type letter of the file format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// `i`
    Int(i64),
    /// `s`
    Str(String),
    /// Any other type letter, kept verbatim (`b` for example).
    Other(char, String),
}

#[derive(Debug, thiserror::Error)]
pub enum ParseError {
    #[error("line {0} is not a `key:type:value` setting")]
    Malformed(usize),
    #[error("unsupported text encoding")]
    Encoding,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    entries: Vec<(String, Value)>,
}

impl Document {
    /// Accepts UTF-16 LE with BOM (what mstsc writes), UTF-8 with or without BOM.
    pub fn from_bytes(_bytes: &[u8]) -> Result<Self, ParseError> {
        todo!()
    }

    pub fn parse(_text: &str) -> Result<Self, ParseError> {
        todo!()
    }

    /// CRLF lines, without secret keys.
    pub fn to_text(&self) -> String {
        todo!()
    }

    /// UTF-16 LE with BOM, as mstsc writes it.
    pub fn to_bytes(&self) -> Vec<u8> {
        todo!()
    }

    pub fn entries(&self) -> &[(String, Value)] {
        &self.entries
    }

    /// Keys are case-insensitive.
    pub fn get(&self, _key: &str) -> Option<&Value> {
        todo!()
    }

    pub fn int(&self, _key: &str) -> Option<i64> {
        todo!()
    }

    pub fn str(&self, _key: &str) -> Option<&str> {
        todo!()
    }

    /// Replaces in place, or appends.
    pub fn set(&mut self, _key: &str, _value: Value) {
        todo!()
    }

    pub fn remove(&mut self, _key: &str) {
        todo!()
    }
}

//! Passes over the value of a header field that we don't know, without making anything of it.
//!
//! Reading it as a [`zvariant::Value`] isn't enough: that fails for a file descriptor, as the fields
//! are read before the descriptors of the message are at hand.

use std::fmt;

use serde::{
    Deserializer,
    de::{DeserializeSeed, Error, IgnoredAny, MapAccess, SeqAccess, Visitor},
};
use zvariant::Signature;

/// A variant: the signature of its value, then the value.
pub(super) struct SkipVariant;

impl<'de> DeserializeSeed<'de> for SkipVariant {
    type Value = ();

    fn deserialize<D>(self, deserializer: D) -> Result<(), D::Error>
    where
        D: Deserializer<'de>,
    {
        deserializer.deserialize_seq(self)
    }
}

impl<'de> Visitor<'de> for SkipVariant {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a variant")
    }

    fn visit_seq<V>(self, mut visitor: V) -> Result<(), V::Error>
    where
        V: SeqAccess<'de>,
    {
        let signature = visitor
            .next_element::<Signature>()?
            .ok_or_else(|| V::Error::invalid_length(0, &self))?;
        visitor
            .next_element_seed(Skip(&signature))?
            .ok_or_else(|| V::Error::invalid_length(1, &self))
    }
}

/// A value of this type.
struct Skip<'s>(&'s Signature);

impl<'de> DeserializeSeed<'de> for Skip<'_> {
    type Value = ();

    fn deserialize<D>(self, deserializer: D) -> Result<(), D::Error>
    where
        D: Deserializer<'de>,
    {
        match self.0 {
            Signature::Unit => Err(D::Error::custom("a variant without a type")),
            // Both take 4 bytes. Read as what it is, a descriptor would be looked up.
            #[cfg(unix)]
            Signature::Fd => deserializer.deserialize_u32(IgnoredAny).map(drop),
            Signature::Bool => deserializer.deserialize_u32(IgnoredAny).map(drop),
            Signature::Variant => SkipVariant.deserialize(deserializer),
            Signature::Array(_) | Signature::Structure(_) => deserializer.deserialize_seq(self),
            Signature::Dict { .. } => deserializer.deserialize_map(self),
            _ => deserializer.deserialize_any(IgnoredAny).map(drop),
        }
    }
}

impl<'de> Visitor<'de> for Skip<'_> {
    type Value = ();

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "a value of type `{}`", self.0)
    }

    fn visit_seq<V>(self, mut visitor: V) -> Result<(), V::Error>
    where
        V: SeqAccess<'de>,
    {
        match self.0 {
            Signature::Structure(fields) => {
                for (index, field) in fields.iter().enumerate() {
                    visitor
                        .next_element_seed(Skip(field))?
                        .ok_or_else(|| V::Error::invalid_length(index, &self))?;
                }
            }
            Signature::Array(child) => {
                while visitor.next_element_seed(Skip(child.signature()))?.is_some() {}
            }
            _ => return Err(V::Error::custom("neither an array nor a structure")),
        }
        Ok(())
    }

    fn visit_map<V>(self, mut visitor: V) -> Result<(), V::Error>
    where
        V: MapAccess<'de>,
    {
        let Signature::Dict { key, value } = self.0 else {
            return Err(V::Error::custom("not a dictionary"));
        };
        while visitor.next_key_seed(Skip(key.signature()))?.is_some() {
            visitor.next_value_seed(Skip(value.signature()))?;
        }
        Ok(())
    }
}

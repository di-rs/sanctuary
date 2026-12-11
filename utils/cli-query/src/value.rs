use crate::number::Number;
use indexmap::IndexMap;
use serde::de::Error as _;
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, MapAccess, SeqAccess, Visitor},
};
use serde_json::value::RawValue;
use std::{fmt, io::Read};

#[derive(Clone, Serialize)]
#[serde(untagged)]
pub enum Json {
    Null,
    Bool(bool),
    Number(Number),
    String(String),
    Array(Vec<Self>),
    Object(IndexMap<String, Self>),
}
impl PartialEq for Json {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Number(a), Self::Number(b)) => a == b,
            (Self::String(a), Self::String(b)) => a == b,
            (Self::Array(a), Self::Array(b)) => a == b,
            (Self::Object(a), Self::Object(b)) => a == b,
            _ => false,
        }
    }
}
struct JsonVisitor;
impl<'de> Visitor<'de> for JsonVisitor {
    type Value = Json;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_unit<E: de::Error>(self) -> Result<Json, E> {
        Ok(Json::Null)
    }
    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Json, E> {
        Ok(Json::Bool(v))
    }
    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Json, E> {
        Json::from_number_str(&v.to_string()).map_err(E::custom)
    }
    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Json, E> {
        Json::from_number_str(&v.to_string()).map_err(E::custom)
    }
    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Json, E> {
        serde_json::Number::from_f64(v)
            .ok_or_else(|| E::custom("invalid number"))
            .and_then(|n| Json::from_number_str(&n.to_string()).map_err(E::custom))
    }
    fn visit_str<E: de::Error>(self, v: &str) -> Result<Json, E> {
        Ok(Json::String(v.to_owned()))
    }
    fn visit_string<E: de::Error>(self, v: String) -> Result<Json, E> {
        Ok(Json::String(v))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Json, A::Error> {
        let mut values = Vec::new();
        while let Some(value) = seq.next_element()? {
            values.push(value);
        }
        Ok(Json::Array(values))
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Json, A::Error> {
        let mut values = IndexMap::new();
        while let Some((key, value)) = map.next_entry()? {
            values.insert(key, value);
        }
        Ok(Json::Object(values))
    }
}
impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_any(JsonVisitor)
    }
}
impl Json {
    /// Parse one JSON value, retaining exact decimal literals and map insertion order.
    ///
    /// # Errors
    /// Returns an error for invalid JSON or excessive nesting.
    pub fn parse(text: &str) -> serde_json::Result<Self> {
        Self::from_raw(serde_json::from_str(text)?, 0)
    }

    /// Parse successive JSON values without rounding a number through binary floating point.
    pub fn stream(reader: impl Read) -> impl Iterator<Item = serde_json::Result<Self>> {
        serde_json::Deserializer::from_reader(reader)
            .into_iter::<Box<RawValue>>()
            .map(|raw| Self::from_raw(&raw?, 0))
    }

    /// Parse a number literal supplied by a query or input format.
    ///
    /// # Errors
    /// Returns an error when the supplied text is not a finite decimal literal.
    pub fn from_number_str(text: &str) -> Result<Self, String> {
        Number::from_literal(text)
            .map(Self::Number)
            .ok_or_else(|| "invalid number".to_owned())
    }

    fn from_raw(raw: &RawValue, depth: u8) -> serde_json::Result<Self> {
        if depth >= 128 {
            return Err(serde_json::Error::custom("recursion limit exceeded"));
        }
        let text = raw.get();
        let child = |value| Self::from_raw(value, depth.saturating_add(1));
        match text.as_bytes().first() {
            Some(b'n') => Ok(Self::Null),
            Some(b't') => Ok(Self::Bool(true)),
            Some(b'f') => Ok(Self::Bool(false)),
            Some(b'"') => serde_json::from_str(text).map(Self::String),
            Some(b'[') => serde_json::from_str::<Vec<&RawValue>>(text)?
                .into_iter()
                .map(child)
                .collect::<Result<_, _>>()
                .map(Self::Array),
            Some(b'{') => serde_json::from_str::<IndexMap<String, &RawValue>>(text)?
                .into_iter()
                .map(|(key, value)| child(value).map(|v| (key, v)))
                .collect::<Result<_, _>>()
                .map(Self::Object),
            _ => Number::from_literal(text)
                .map(Self::Number)
                .ok_or_else(|| serde_json::Error::custom("invalid number")),
        }
    }

    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "boolean",
            Self::Number(_) => "number",
            Self::String(_) => "string",
            Self::Array(_) => "array",
            Self::Object(_) => "object",
        }
    }
    #[must_use]
    pub const fn truth(&self) -> bool {
        !matches!(self, Self::Null | Self::Bool(false))
    }
    pub fn sort(&mut self) {
        match self {
            Self::Object(items) => {
                items.sort_keys();
                for v in items.values_mut() {
                    v.sort();
                }
            }
            Self::Array(items) => {
                for v in items {
                    v.sort();
                }
            }
            _ => {}
        }
    }
    /// # Errors
    /// Scalars cannot be iterated as arrays or objects.
    pub fn members(self) -> Result<Vec<Self>, String> {
        match self {
            Self::Array(items) => Ok(items),
            Self::Object(items) => Ok(items.into_values().collect()),
            other => Err(format!("cannot iterate over {}", other.kind())),
        }
    }
}

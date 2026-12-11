use serde::de::{
    DeserializeSeed, Deserializer, EnumAccess, IgnoredAny, MapAccess, SeqAccess, VariantAccess,
    Visitor,
};
use serde_yaml_ng::{
    Mapping, Value,
    value::{Tag, TaggedValue},
};
use std::fmt;

use crate::sources::{KeyId, Sources};
use std::collections::HashSet;

pub enum Node {
    Scalar(Value),
    Sequence(Vec<Self>),
    Mapping(Vec<Entry>),
}

pub struct Entry {
    key: Value,
    id: Option<KeyId>,
    value: Node,
}

impl Node {
    // Flatten donors in source order before reducing native YAML keys. This
    // retains both key identity across aliases and the position of overrides.
    fn flatten(entries: Vec<Entry>, merge_key: &str) -> Result<Vec<Entry>, &'static str> {
        let mut own = Vec::new();
        let mut inherited = Vec::new();
        let mut seen = HashSet::new();
        for entry in entries {
            if entry.key.as_str() != Some(merge_key) {
                own.push(entry);
                continue;
            }
            let donors = match entry.value {
                Self::Sequence(items) => items,
                donor => vec![donor],
            };
            for donor in donors {
                let Self::Mapping(map) = donor else {
                    return Err("a merge source must be a mapping");
                };
                inherited.extend(
                    Self::flatten(map, merge_key)?
                        .into_iter()
                        .filter(|e| e.id.is_none_or(|id| seen.insert(id))),
                );
            }
        }
        inherited.extend(own);
        Ok(inherited)
    }

    pub fn finish(self, merge_key: &str) -> Result<Value, &'static str> {
        match self {
            Self::Mapping(entries) => {
                let mut map = Mapping::new();
                for entry in Self::flatten(entries, merge_key)? {
                    map.insert(entry.key, entry.value.finish(merge_key)?);
                }
                Ok(Value::Mapping(map))
            }
            Self::Sequence(items) => Ok(Value::Sequence(
                items
                    .into_iter()
                    .map(|n| n.finish(merge_key))
                    .collect::<Result<_, _>>()?,
            )),
            Self::Scalar(Value::String(s)) if s == merge_key => Ok(Value::from("<<")),
            Self::Scalar(value) => Ok(value),
        }
    }
}

#[derive(Clone, Copy)]
pub struct Document<'a> {
    pub prefix: &'a str,
    pub null_key: &'a str,
    pub sources: &'a Sources,
    pub node: Option<usize>,
}

impl Document<'_> {
    fn child(self, index: usize) -> Self {
        Self {
            node: self.sources.child(self.node, index),
            ..self
        }
    }
}

impl<'de> DeserializeSeed<'de> for Document<'_> {
    type Value = Node;
    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Node, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Document<'_> {
    type Value = Node;
    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a YAML value")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut entries: A) -> Result<Node, A::Error> {
        let mut map = Vec::new();
        loop {
            let index = map.len().saturating_mul(2);
            let source_key = self.child(index);
            let Some(key) = entries.next_key_seed(source_key)? else {
                break;
            };
            let key = match key {
                Node::Scalar(Value::Null) => Value::from(self.null_key),
                Node::Scalar(key) => key,
                _ => {
                    return Err(serde::de::Error::custom(
                        "a JSON object key must be a scalar",
                    ));
                }
            };
            map.push(Entry {
                key,
                id: self.sources.key(source_key.node),
                value: entries.next_value_seed(self.child(index.saturating_add(1)))?,
            });
        }
        Ok(Node::Mapping(map))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut entries: A) -> Result<Node, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = entries.next_element_seed(self.child(items.len()))? {
            items.push(item);
        }
        Ok(Node::Sequence(items))
    }
    fn visit_unit<E>(self) -> Result<Node, E> {
        Ok(Node::Scalar(Value::Null))
    }
    fn visit_bool<E>(self, value: bool) -> Result<Node, E> {
        Ok(Node::Scalar(Value::from(value)))
    }
    fn visit_i64<E>(self, value: i64) -> Result<Node, E> {
        Ok(Node::Scalar(Value::from(value)))
    }
    fn visit_u64<E>(self, value: u64) -> Result<Node, E> {
        Ok(Node::Scalar(Value::from(value)))
    }
    fn visit_f64<E>(self, value: f64) -> Result<Node, E> {
        Ok(Node::Scalar(Value::from(value)))
    }
    fn visit_str<E>(self, value: &str) -> Result<Node, E> {
        Ok(Node::Scalar(Value::from(value)))
    }
    fn visit_string<E>(self, value: String) -> Result<Node, E> {
        Ok(Node::Scalar(Value::from(value)))
    }
    fn visit_enum<A: EnumAccess<'de>>(self, tag: A) -> Result<Node, A::Error> {
        let (tag, contents) = tag.variant::<String>()?;
        if let Some(marker) = tag.strip_prefix(self.prefix) {
            if marker.ends_with("_invalid-int") {
                return Err(serde::de::Error::custom(
                    "invalid explicitly tagged YAML integer",
                ));
            }
            contents.newtype_variant::<IgnoredAny>()?;
            return Ok(Node::Scalar(if tag == self.null_key {
                Value::Null
            } else {
                Value::String(tag)
            }));
        }
        let value = contents.newtype_variant::<Value>()?;
        Ok(Node::Scalar(Value::Tagged(Box::new(TaggedValue {
            tag: Tag::new(tag),
            value,
        }))))
    }
}

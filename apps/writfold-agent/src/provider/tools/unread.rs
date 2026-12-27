//! A call whose arguments do not read (#1836): what is said of it.
use super::{declared, known};
use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use writfold_harness::port::ModelStep;

/// The most of an unread call's arguments that are kept.
const KEPT: usize = 4_096;

/// A call of a tool there is whose arguments did not read (#1836): it is
/// refused alone. `None` for a name no tool has.
pub(in crate::provider) fn unread(name: &str, arguments: &str, why: &str) -> Option<ModelStep> {
    let (tool, kind) = known(name)?;
    let why = why.strip_prefix(&format!("{name}: ")).unwrap_or(why);
    let takes = declared(tool).join(", ");
    Some(ModelStep::Unread {
        tool: tool.to_owned(),
        kind,
        args: arguments.chars().take(KEPT).collect(),
        why: format!("{name}: {why}; next: {name} takes {takes}"),
    })
}

/// A key given twice in one object, including objects inside lists such
/// as `edit.edits`. A JSON `Value` would already have lost the first one.
pub(super) fn doubled(arguments: &str) -> serde_json::Result<Option<String>> {
    Keys.deserialize(&mut serde_json::Deserializer::from_str(arguments))
}

struct Keys;

impl<'de> DeserializeSeed<'de> for Keys {
    type Value = Option<String>;

    fn deserialize<D: Deserializer<'de>>(self, reader: D) -> Result<Self::Value, D::Error> {
        reader.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Keys {
    type Value = Option<String>;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
        let (mut seen, mut twice) = (std::collections::BTreeSet::new(), None);
        while let Some(key) = map.next_key::<String>()? {
            if !seen.insert(key.clone()) {
                twice.get_or_insert(key);
            }
            twice = twice.or(map.next_value_seed(Keys)?);
        }
        Ok(twice)
    }

    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Self::Value, S::Error> {
        let mut twice = None;
        while let Some(nested) = seq.next_element_seed(Keys)? {
            twice = twice.or(nested);
        }
        Ok(twice)
    }

    fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_i64<E>(self, _: i64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_u64<E>(self, _: u64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_f64<E>(self, _: f64) -> Result<Self::Value, E> {
        Ok(None)
    }
}

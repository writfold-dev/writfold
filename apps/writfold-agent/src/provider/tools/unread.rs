//! A call whose arguments do not read (#1836): what is said of it.
use super::{declared, known};
use serde::de::{Deserializer as _, IgnoredAny, MapAccess, Visitor};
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

/// A key the arguments give more than once: the reader would keep one of
/// the two and say nothing.
pub(super) fn doubled(arguments: &str) -> Option<String> {
    struct Keys;
    impl<'de> Visitor<'de> for Keys {
        type Value = Option<String>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("an object")
        }
        fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self::Value, M::Error> {
            let (mut seen, mut twice) = (std::collections::BTreeSet::new(), None);
            while let Some((key, IgnoredAny)) = map.next_entry::<String, IgnoredAny>()? {
                if !seen.insert(key.clone()) {
                    twice.get_or_insert(key);
                }
            }
            Ok(twice)
        }
    }
    let mut reader = serde_json::Deserializer::from_str(arguments);
    (&mut reader).deserialize_map(Keys).ok().flatten()
}

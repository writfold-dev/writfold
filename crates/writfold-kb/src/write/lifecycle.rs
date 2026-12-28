//! Vocabulary lifecycle lookup for an asset or relationship record.
//! State changes are planned in [`crate::govern::lifecycle`].
use crate::index::query::Rec;
use crate::vocab::Vocabulary;
use crate::vocab::chain::Taken;
use crate::vocab::places::{Owner, owner};

/// The key that holds the record's state word and the lifecycle its kind
/// or relation names, when it names one.
pub(crate) fn named(v: &Vocabulary, rec: &Rec) -> Option<(&'static str, String, String)> {
    match rec.kind.as_str() {
        "asset" => match owner(&v.kinds, "", &rec.field("kind")?) {
            Owner::Read(kind) => {
                let Taken::Named(name, ns) = v.lifecycle_of(kind.index) else {
                    return None;
                };
                Some(("lifecycle", name.to_owned(), ns.to_owned()))
            }
            _ => None,
        },
        _ => match owner(&v.relations, "", &rec.field("type")?) {
            Owner::Read(relation) => {
                let life = relation.lifecycle.clone()?;
                Some(("status", life, relation.ns.to_owned()))
            }
            _ => None,
        },
    }
}

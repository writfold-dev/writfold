//! The two words `kb vocab check` and `find --where` read alike (#340):
//! whether a link counts ([`Closes::live`], `writfold_core::vocab::live`,
//! `Calculus.Instance.live`), read by a counted relation and by `out:` and
//! `in:`; and whether a key is there ([`present`],
//! `writfold_core::vocab::present`, `Calculus.Instance.Held.present`), read
//! by a `required` place and by `has:`. The kernel decides; this reads a
//! status, a lifecycle's final states and a raw JSON value (tested IO).
use super::Vocabulary;
use super::places::{Owner, owner};
use super::places_rel::Table;
use serde_json::Value;
use writfold_core::guard::Fact;
use writfold_core::vocab::{Held, live};

/// Statuses no lifecycle needs to name: a link in one is over. The same
/// list as `closedWords` in `proofs/Calculus/Instance.lean` (a test ties
/// the two).
pub const CLOSED: [&str; 2] = ["closed", "retired"];

/// What ends a link of one relation: the final states of its lifecycle,
/// and whether they could be told (a lifecycle named and not read is not).
pub struct Closes {
    finals: Vec<String>,
    told: bool,
}

impl Closes {
    /// The final states the table a relation takes gives
    /// (`Calculus.Instance.Table.finals`).
    pub fn of(table: &Table<'_>) -> Self {
        let (finals, told) = match table {
            Table::Declared(l) => (l.finals.clone(), true),
            Table::Unread => (Vec::new(), false),
            Table::Builtin => (Vec::new(), true),
        };
        Closes { finals, told }
    }

    /// The relation `name` as a record or a query writes it (from the root
    /// namespace): its declaration's lifecycle; a type nothing declares
    /// has none, and one whose file did not read cannot be told.
    pub fn named(v: Option<&Vocabulary>, name: &str) -> Self {
        let Some(v) = v else {
            return Self::of(&Table::Builtin);
        };
        match owner(&v.relations, "", name) {
            Owner::Read(hit) => Self::of(&Table::of(v, hit.ns, hit.lifecycle.as_deref())),
            Owner::Unread => Self::of(&Table::Unread),
            Owner::Absent => Self::of(&Table::Builtin),
        }
    }

    /// Whether a link with this status counts: met, unmet, or unknown when
    /// the lifecycle did not read and the status is no closed word.
    pub fn live(&self, status: &str) -> Fact {
        let (closed, last) = self.flags(status);
        live(closed, self.told, last)
    }

    /// The two words the kernel reads of a status: it is a built-in closed
    /// word; it is a final state of the lifecycle.
    pub fn flags(&self, status: &str) -> (bool, bool) {
        let closed = CLOSED.contains(&status);
        let last = self.finals.iter().any(|f| f == status);
        (closed, last)
    }

    /// Whether the relation's lifecycle was told (read, or none named).
    pub fn told(&self) -> bool {
        self.told
    }
}

/// How a record holds a value, as its raw JSON has it.
pub fn held(value: Option<&Value>) -> Held {
    match value {
        None => Held::Absent,
        Some(Value::Null) => Held::Null,
        Some(Value::String(s)) if s.trim().is_empty() => Held::Blank,
        Some(Value::String(_)) => Held::Text,
        Some(Value::Number(_)) => Held::Number,
        Some(Value::Bool(_)) => Held::Bool,
        Some(Value::Array(items)) => Held::List(items.iter().any(Value::is_string)),
        Some(Value::Object(_)) => Held::Object,
    }
}

/// What the record's kind chain declares a key to be.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Typed {
    /// No field: `false` is no value.
    No,
    /// A field of one value.
    Value,
    /// A list field: a non-empty array of any items is there (#940).
    List,
}

/// Whether `key` is there in a record's raw JSON.
pub fn present(raw: Option<&Value>, key: &str, typed: Typed) -> bool {
    let value = raw.and_then(|r| r.get(key));
    let held = match (value, typed) {
        (Some(Value::Array(items)), Typed::List) => Held::List(!items.is_empty()),
        _ => held(value),
    };
    writfold_core::vocab::present(held, typed != Typed::No)
}

/// [`present`] as a `required` place and `has:` judge it: `typed` is what a
/// field that read declares the key to be, `whole` whether the record's
/// kind chain read to its root. Calls the proved [`writfold_core::vocab::presence`]
/// kernel; while the chain did not read whole, an untyped non-empty non-string
/// list may also be typed by a hidden list field (#1659, #1660).
pub fn presence(raw: Option<&Value>, key: &str, typed: Option<Typed>, whole: bool) -> Fact {
    let value = raw.and_then(|r| r.get(key));
    if typed.is_none()
        && !whole
        && let Some(Value::Array(items)) = value
        && !items.is_empty()
        && !items.iter().any(Value::is_string)
    {
        return Fact::Unknown;
    }
    let held_val = match (value, typed) {
        (Some(Value::Array(items)), Some(Typed::List)) => Held::List(!items.is_empty()),
        _ => held(value),
    };
    writfold_core::vocab::presence(held_val, typed.is_some(), whole)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The closed words are said once: the Lean definition every theorem
    /// about a live link reads is this list.
    #[test]
    fn the_closed_words_are_the_calculus_words() {
        let lean = include_str!("../../../../proofs/Calculus/Instance.lean");
        let quoted: Vec<String> = CLOSED.iter().map(|w| format!("{w:?}")).collect();
        let line = format!("def closedWords : List String := [{}]", quoted.join(", "));
        assert!(lean.contains(&line), "{line}");
    }

    #[test]
    fn a_link_counts_by_its_status() {
        let builtin = Closes::of(&Table::Builtin);
        assert_eq!(builtin.live("closed"), Fact::Unmet);
        assert_eq!(builtin.live("retired"), Fact::Unmet);
        assert_eq!(builtin.live("explicit"), Fact::Met);
        let unread = Closes::of(&Table::Unread);
        assert_eq!(unread.live("closed"), Fact::Unmet);
        assert_eq!(unread.live("explicit"), Fact::Unknown);
    }

    #[test]
    fn present_is_what_required_reads() {
        let raw = json!({"a": [], "b": {"team": "x"}, "c": true, "d": " ", "e": null,
            "f": ["x"], "g": [1], "h": 0, "i": "x", "j": false});
        let raw = Some(&raw);
        for key in ["a", "b", "c", "d", "e", "g", "j", "missing"] {
            assert!(!present(raw, key, Typed::No), "{key}");
        }
        for key in ["f", "h", "i"] {
            assert!(present(raw, key, Typed::No), "{key}");
        }
        assert!(present(raw, "c", Typed::Value) && present(raw, "j", Typed::Value));
        assert!(!present(None, "i", Typed::Value));
        // A list field takes items of any type (#940).
        assert!(present(raw, "g", Typed::List) && !present(raw, "a", Typed::List));
    }
}

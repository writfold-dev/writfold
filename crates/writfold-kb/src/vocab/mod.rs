//! A team's vocabulary (#275 to #279, RFC 2026-11-30-user-vocabulary):
//! asset kinds, relations and lifecycles declared in TOML under
//! `.writfold/vocabulary/`. The decisions are `writfold_core::vocab` (law
//! V) and `writfold_core::life::way_of` (law T over a table that is
//! data). Here are the readers of the three schemas ([`decl`],
//! [`decl_life`]), the directories read whole or not ([`load`]), a
//! record's places as the kernel's two words ([`places`]), `kb vocab`
//! and `kb vocab check` ([`check`]) and their rows ([`render`]). All of
//! it is tested IO: no decision is made outside the kernel.

pub mod acyclic;
pub mod admit;
pub mod builtin;
pub mod chain;
pub mod check;
pub mod cited;
pub mod counted;
pub mod decl;
pub mod decl_field;
pub mod decl_invariants;
pub mod decl_life;
pub mod decl_needs;
mod decl_pairs;
pub mod fmt_cmd;
mod fmt_migrate;
pub mod link_end;
pub mod listing;
pub mod live;
pub mod load;
pub mod load_vocab;
mod lower_vocab;
mod lower_vocab_field;
mod lower_vocab_life;
pub mod names;
pub mod normal;
pub mod normal_life;
mod parts;
pub mod places;
mod places_field;
pub mod places_kind;
pub mod places_rel;
pub mod print;
mod print_field;
mod print_life;
pub mod print_words;
pub mod render;
pub mod row;
pub mod rule_check;
mod rule_check_lookup;
pub mod rule_compile;
mod rule_compile_set;
pub mod rule_eval;
pub mod rule_view;
pub mod sema;
mod sema_builtin;
pub mod sema_field;
mod sema_graph;
pub mod sema_invariant;
mod sema_kind;
pub mod sema_life;
mod sema_meet;
pub mod snapshot;
mod snapshot_in;
pub use crate::parse::vref;
pub mod walk;
pub mod wf;
pub mod wf_render;

use crate::defs::Spanned;
pub use load::{Group, Parsed, Vocabulary, load};
use writfold_sources::diag::Span;

pub const LINK_TYPES: [&str; 10] = [
    "alerts-on",
    "consumes",
    "defines-contract-for",
    "depends-on",
    "deploys",
    "documents",
    "implements",
    "monitors",
    "owned-by",
    "produces",
];

/// Where the vocabulary lives, under the KB root.
pub const DIR: &str = ".writfold/vocabulary";
/// The three directories under it, one per schema.
pub use crate::parse::vref::{KINDS, LIFECYCLES, RELATIONS};

/// The schema of an asset-kind definition (`kinds/<kind>.toml`).
pub const KIND_SCHEMA: &str = "writfold-asset-kind/1";
/// The schema of a relation definition (`relations/<relation>.toml`).
pub const RELATION_SCHEMA: &str = "writfold-relation/1";
/// The schema of a lifecycle definition (`lifecycles/<lifecycle>.toml`).
pub const LIFECYCLE_SCHEMA: &str = "writfold-lifecycle/1";

/// Where a declaration is written: the file as rows show it, and a line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Decl {
    pub path: String,
    pub line: u32,
}

/// A list of words and the line its key is on; `spans` has the span of
/// each word, in the same order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Words {
    pub words: Vec<String>,
    pub line: u32,
    pub spans: Vec<Span>,
}

/// The type a field's value takes (`type = "string"`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FieldType {
    String,
    Integer,
    Boolean,
    /// An array of `items` (#940).
    List,
    /// The name of an asset (#940).
    Ref,
}

impl FieldType {
    pub const WORDS: [&'static str; 5] = ["string", "integer", "boolean", "list", "ref"];
    /// What `items` may be: no list of lists.
    pub const ITEMS: [&'static str; 4] = ["string", "integer", "boolean", "ref"];

    pub fn word(self) -> &'static str {
        match self {
            FieldType::String => "string",
            FieldType::Integer => "integer",
            FieldType::Boolean => "boolean",
            FieldType::List => "list",
            FieldType::Ref => "ref",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        match word {
            "string" => Some(FieldType::String),
            "integer" => Some(FieldType::Integer),
            "boolean" => Some(FieldType::Boolean),
            "list" => Some(FieldType::List),
            "ref" => Some(FieldType::Ref),
            _ => None,
        }
    }
}

/// The form a string's text must have (`format = "date"`, #939): the
/// forms the KB itself writes, read by the parsers it already has. No
/// clock is read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    Date,
    Datetime,
    Duration,
}

impl Format {
    pub const WORDS: [&'static str; 3] = ["date", "datetime", "duration"];

    pub fn word(self) -> &'static str {
        match self {
            Format::Date => "date",
            Format::Datetime => "datetime",
            Format::Duration => "duration",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        match word {
            "date" => Some(Format::Date),
            "datetime" => Some(Format::Datetime),
            "duration" => Some(Format::Duration),
            _ => None,
        }
    }

    /// What a text of this form is, in words.
    pub fn takes(self) -> &'static str {
        match self {
            Format::Date => "a date (YYYY-MM-DD)",
            Format::Datetime => "a datetime (YYYY-MM-DDTHH:MM:SSZ)",
            Format::Duration => "a duration (<N>d or <N>h)",
        }
    }

    /// Whether `text` has this form. The parsers also read looser texts
    /// (a date before a time, space around it), so the shape is held here.
    pub fn holds(self, text: &str) -> bool {
        use writfold_sources::instant::{Ttl, parse, ttl};
        let shaped = |like: &str| {
            let fits = |(c, want): (u8, u8)| match want {
                b'0' => c.is_ascii_digit(),
                _ => c == want,
            };
            text.len() == like.len() && text.bytes().zip(like.bytes()).all(fits)
        };
        match self {
            Format::Date => shaped("0000-00-00") && parse(text).is_some(),
            Format::Datetime => shaped("0000-00-00T00:00:00Z") && parse(text).is_some(),
            Format::Duration => {
                text == text.trim() && matches!(ttl(Some(text)), Some(Ttl::Seconds(_)))
            }
        }
    }
}

/// One value an `enum` lists: a string, or an integer.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Allowed {
    Text(String),
    Int(i64),
}

impl Allowed {
    /// As the file writes it: `"low"`, `3`.
    pub fn shown(&self) -> String {
        match self {
            Allowed::Text(t) => format!("{t:?}"),
            Allowed::Int(n) => n.to_string(),
        }
    }
}

/// A `[field.<key>]` table of a kind: the type and limits a record's key
/// takes. `header` is the table's header, `key` the key's segment.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FieldDecl {
    pub key: Spanned<String>,
    pub header: Span,
    pub ty: Spanned<FieldType>,
    pub minimum: Option<Spanned<i64>>,
    pub maximum: Option<Spanned<i64>>,
    /// `enum`, with the span of each value; never empty.
    pub allowed: Option<Vec<Spanned<Allowed>>>,
    /// `format`: the form a string's text has.
    pub format: Option<Spanned<Format>>,
    /// `nullable = true`, with where it says so.
    pub nullable: Option<Span>,
    /// `items`: what each item of a list is; a list has it.
    pub items: Option<Spanned<FieldType>>,
    /// `to`: the kinds a `ref` may name; `None` is any asset.
    pub to: Option<Words>,
    /// `via`: relation name a single-valued `ref` field produces (#1815, #1759).
    pub via: Option<Spanned<String>>,
}

impl FieldDecl {
    /// What `enum`, `format`, the bounds and `to` speak of: each item of a
    /// list, else the value.
    pub fn element(&self) -> FieldType {
        match (self.ty.value, &self.items) {
            (FieldType::List, Some(items)) => items.value,
            (ty, _) => ty,
        }
    }
}

/// How many records of the relation may start from one record
/// (`each_from`, #284).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EachFrom {
    One,
    Some,
    AtMostOne,
}

impl EachFrom {
    pub const WORDS: [&'static str; 3] = ["one", "some", "at-most-one"];

    pub fn word(self) -> &'static str {
        match self {
            EachFrom::One => "one",
            EachFrom::Some => "some",
            EachFrom::AtMostOne => "at-most-one",
        }
    }

    pub fn of(word: &str) -> Option<Self> {
        match word {
            "one" => Some(EachFrom::One),
            "some" => Some(EachFrom::Some),
            "at-most-one" => Some(EachFrom::AtMostOne),
            _ => None,
        }
    }
}

/// One `[needs]` entry of a lifecycle (#285): the edge its key names and
/// the words that must hold before that change.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Need {
    pub edge: (String, String),
    pub key: Spanned<String>,
    pub gates: Vec<String>,
}

/// An asset kind (`writfold-asset-kind/1` or `.vocab`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Kind {
    pub name: String,
    pub description: String,
    /// `abstract kind`: never a record's own kind (#1756, #1815).
    pub is_abstract: bool,
    /// `extend kind <builtin>`: narrows a built-in record kind (#1763, #1815).
    pub is_extend: bool,
    /// The lifecycle whose states the kind's state word takes.
    pub lifecycle: Option<String>,
    pub lifecycle_at: Option<Span>,
    /// The kinds this one is a subkind of (`is_a`, #283, #1814): a single
    /// string or a list of kind names.
    pub is_a: Vec<Spanned<String>>,
    pub required: Vec<String>,
    pub required_at: Vec<Span>,
    pub fields: Vec<FieldDecl>,
    pub at: Decl,
}

/// A relation's `pairs` (#941): the pairs of kinds a link's two ends may
/// be, and the kinds of each side once.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Pairs {
    pub list: Vec<(String, String)>,
    pub line: u32,
    pub left: Words,
    pub right: Words,
}

impl Relation {
    /// The kinds a link may start at: `from`, or the left kinds of `pairs`.
    pub fn left(&self) -> Option<&Words> {
        self.pairs
            .as_ref()
            .map_or(self.from.as_ref(), |p| Some(&p.left))
    }

    /// The kinds a link may end at: `to`, or the right kinds of `pairs`.
    pub fn right(&self) -> Option<&Words> {
        self.pairs
            .as_ref()
            .map_or(self.to.as_ref(), |p| Some(&p.right))
    }
}

/// A relation (`writfold-relation/1` or `.vocab`): `None` for an end is "any kind".
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Relation {
    pub name: String,
    pub description: String,
    pub from: Option<Words>,
    pub to: Option<Words>,
    /// `pairs`, written instead of `from` and `to`.
    pub pairs: Option<Pairs>,
    pub lifecycle: Option<String>,
    pub lifecycle_at: Option<Span>,
    pub each_from: Option<Spanned<EachFrom>>,
    /// `source per target` cardinality (#1756, #1815).
    pub each_to: Option<Spanned<EachFrom>>,
    /// `acyclic` relation constraint (#1755, #1815).
    pub acyclic: Option<Span>,
    pub at: Decl,
}

/// A rule declared in `.vocab` (`rule NAME "desc" { Formula }`, #1759, #1815).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuleDecl {
    pub name: String,
    pub description: String,
    pub formula: writfold_records::vocab::ast::Formula,
    pub at: Decl,
    pub span: Span,
}

/// A lifecycle (`writfold-lifecycle/1`): its states and the changes it
/// lists, `past` ones taken only on the record. The `_at` lists hold the
/// span of each item, in the same order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Lifecycle {
    pub name: String,
    pub states: Vec<String>,
    pub states_at: Vec<Span>,
    pub edges: Vec<(String, String)>,
    pub edges_at: Vec<Span>,
    pub past: Vec<(String, String)>,
    pub past_at: Vec<Span>,
    pub finals: Vec<String>,
    pub finals_at: Vec<Span>,
    pub needs: Vec<Need>,
    pub invariants: Vec<decl_invariants::Invariant>,
    pub at: Decl,
}

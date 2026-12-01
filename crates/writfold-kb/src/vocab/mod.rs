//! A team's vocabulary (#275 to #279, RFC 2026-11-30-user-vocabulary):
//! asset kinds, relations and lifecycles declared in TOML under
//! `.writfold/vocabulary/`. The decisions are `writfold_core::vocab` (law
//! V) and `writfold_core::life::way_of` (law T over a table that is
//! data). Here are the readers of the three schemas ([`decl`],
//! [`decl_life`]), the directories read whole or not ([`load`]), a
//! record's places as the kernel's two words ([`places`]), `kb vocab`
//! and `kb vocab check` ([`check`]) and their rows ([`render`]). All of
//! it is tested IO: no decision is made outside the kernel.

pub mod admit;
pub mod check;
pub mod decl;
pub mod decl_life;
pub mod listing;
pub mod load;
pub mod places;
pub mod places_rel;
pub mod render;
pub mod since;

pub use load::{Group, Parsed, Vocabulary, load};

/// Where the vocabulary lives, under the KB root.
pub const DIR: &str = ".writfold/vocabulary";
/// The three directories under it, one per schema.
pub const KINDS: &str = ".writfold/vocabulary/kinds";
pub const RELATIONS: &str = ".writfold/vocabulary/relations";
pub const LIFECYCLES: &str = ".writfold/vocabulary/lifecycles";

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

/// A list of words and the line its key is on.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Words {
    pub words: Vec<String>,
    pub line: u32,
}

/// An asset kind (`writfold-asset-kind/1`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Kind {
    pub name: String,
    pub description: String,
    /// The lifecycle whose states the kind's state word takes.
    pub lifecycle: Option<String>,
    pub required: Vec<String>,
    pub at: Decl,
}

/// A relation (`writfold-relation/1`): `None` for an end is "any kind".
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Relation {
    pub name: String,
    pub description: String,
    pub from: Option<Words>,
    pub to: Option<Words>,
    pub lifecycle: Option<String>,
    pub at: Decl,
}

/// A lifecycle (`writfold-lifecycle/1`): its states and the changes it
/// lists, `past` ones taken only on the record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Lifecycle {
    pub name: String,
    pub states: Vec<String>,
    pub edges: Vec<(String, String)>,
    pub past: Vec<(String, String)>,
    pub finals: Vec<String>,
    pub at: Decl,
}

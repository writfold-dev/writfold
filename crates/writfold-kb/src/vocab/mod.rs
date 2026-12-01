//! A team's vocabulary (#275 to #279, RFC 2026-11-30-user-vocabulary):
//! asset kinds, relations and lifecycles declared in TOML under
//! `.writfold/vocabulary/`. The decisions are `writfold_core::vocab` (law
//! V) and `writfold_core::life::way_of` (law T over a table that is
//! data); the readers come with #276.

/// The schema of an asset-kind definition (`kinds/<kind>.toml`).
pub const KIND_SCHEMA: &str = "writfold-asset-kind/1";
/// The schema of a relation definition (`relations/<relation>.toml`).
pub const RELATION_SCHEMA: &str = "writfold-relation/1";
/// The schema of a lifecycle definition (`lifecycles/<lifecycle>.toml`).
pub const LIFECYCLE_SCHEMA: &str = "writfold-lifecycle/1";

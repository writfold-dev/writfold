//! `--where EXPR` (#311, #314, RFC 2026-12-02-kb-queries-in-ontology-terms):
//! a conjunction of atoms over the asset records, in the words a
//! vocabulary declares. [`expr`] reads the text (tested, with a column on
//! every fault), [`check`] refuses a name no declaration speaks of before
//! any query runs, [`eval`] gives each atom its fact (the kernel's
//! `query::holds`, `negate`, `matched`) and [`listing`] counts the rows
//! (the kernel's `query::any`). Nothing here decides what a fact means;
//! `find` without `--where` never reaches this module.

pub mod check;
pub mod eval;
pub mod expr;
pub mod listing;

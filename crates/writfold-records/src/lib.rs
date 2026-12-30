//! What one file of a KB means, from its path and its bytes: no file is
//! read here, nor a clock, a process or a database (#104).
#![cfg_attr(
    not(test),
    deny(clippy::indexing_slicing, clippy::arithmetic_side_effects)
)]

pub mod cursor;
pub mod hex;
pub mod layout;
pub mod model;
pub mod parse;
pub mod provenance;
pub mod repo_url;
pub mod vocab;

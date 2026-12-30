//! Proved terminal-cell layout kernel (#1400, RFC 2026-12-24-layout-kernel).
//!
//! No IO, no strings, no dependencies, `no_std` plus `alloc`. Every decision
//! in `cut`, `row`, and `sticky` is translated to Lean 4 by Charon/Aeneas and
//! proved in `proofs/cells/` (a Lake project of its own, separate from Core's
//! `proofs/`).
#![no_std]
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented
)]

extern crate alloc;

#[cfg(any(test, kani))]
pub mod bounded;
pub mod cut;
pub mod row;
pub mod sticky;

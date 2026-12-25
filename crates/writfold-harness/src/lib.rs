//! The harness engine (scaffold for #463; mocks only, no provider, no
//! real tool and no Core policy wired).
//!
//! One rule shapes every module: **a state change is an [`event::Event`]
//! given to [`engine::Engine::step`], and an effect is a
//! [`event::Command`] it returns.** Nothing here reads a clock, a file, a
//! terminal or a socket. The edge (`apps/writfold-agent`) samples time into
//! `Tick` events, runs models, tools and Core's policy, and reports what
//! happened as further events. A recorded list of events therefore replays
//! to the same commands.
//!
//! The decision of *which* command follows *which* event for one agent's
//! turn is [`turn::step`], the kernel `writfold_core::native::turn`,
//! translated by Charon/Aeneas and proved in Lean (#464).
#![forbid(unsafe_code)]

pub mod argv;
pub mod bus;
pub mod children;
pub mod compaction;
pub mod detail;
pub mod did;
pub mod digest;
pub mod drive;
pub mod engine;
pub mod event;
pub mod id;
pub mod instructions;
pub mod intake;
pub mod mock;
pub mod names;
pub mod port;
pub mod profile;
pub mod question;
pub mod replay;
pub mod rung;
pub mod site;
pub mod standings;
pub mod tool;
pub use tool::claim;
pub mod turn;
pub mod wants;
pub mod web;

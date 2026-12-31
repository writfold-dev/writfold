//! What the harness shows, as plain data (scaffold for #453).
//!
//! The engine tells a presentation what changed ([`View`] values). This
//! crate turns them into a [`scene::Scene`], lays the scene out into
//! [`line::Line`]s, and says which lines go where:
//!
//! - **Committed** lines belong to blocks that can no longer change. They
//!   are written once, into the terminal's own scrollback, and are never
//!   repainted.
//! - **Live** lines are the small region at the bottom that still changes:
//!   the open blocks and the agent rows. Only this region is diffed
//!   ([`damage::diff`]) and repainted, at most once per frame interval
//!   ([`clock::FrameClock`]).
//!
//! Nothing here touches a terminal, a clock or a thread, so a recorded list
//! of views lays out to the same lines every time.
//!
//! [`View`]: writfold_harness::event::View
#![forbid(unsafe_code)]

pub mod cache;
pub mod cells;
pub mod choose;
pub mod clock;
mod closing;
pub mod colour;
pub mod damage;
pub mod decide;
pub mod declared;
pub mod drafts;
pub mod drawn;
pub mod effort;
pub mod glyph;
pub mod goal;
pub mod inert;
pub mod keyboard;
pub mod layout;
pub mod line;
pub mod list;
pub mod live;
pub mod login;
pub mod markdown;
pub mod models;
pub mod modes;
pub mod offer_box;
pub mod open_box;
pub mod openview;
pub mod owner;
pub mod paste_view;
pub mod paths;
pub mod picker;
pub mod place;
pub mod plan;
pub mod presence;
pub mod rank;
pub mod refusal;
pub mod report;
pub mod result;
pub mod review_box;
pub mod rows;
pub mod scene;
pub mod search;
pub mod sessions;
pub mod slash;
pub mod status;
pub mod sticky;
pub mod tab;
pub mod tape;
pub mod transcript;
pub mod usage;
pub mod words;
pub mod working;

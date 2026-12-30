//! Writfold's one fetch path (#677). The crawler (`writfold-crawl`) and the
//! agent's `web` tool both fetch through this crate, so the allowlist, the
//! robots.txt rule, the size and time caps, the redirects judged against the
//! allowlist, the refusal of credentials in a URL and the create-new snapshot
//! writes are one implementation, under the proved kernel
//! `writfold_core::crawl`. Nothing else in the workspace opens a socket for
//! reading the web.
#![forbid(unsafe_code)]

pub mod config;
pub mod fetch;
pub mod net;
pub mod robots;
pub mod run;
pub mod store;
pub mod url;

/// The snapshot record, layout and citation helpers the fetch path uses.
pub use writfold_sources::{citations, snapshot};

//! `compose`: hermetic Starlark guest that only looks and returns a value
//! (#1863, #1864, RFC `docs/rfcs/2026-12-27-a-script-looks-and-proposes.md`).
//!
//! One adapter knows the pinned Starlark guest (`starlark = "=0.14.3"`).
//! Every live script executes inside a confined worker subprocess (`--compose-worker`)
//! with nothing granted (empty bubblewrap sandbox when available, plus cleared
//! environment and kernel `RLIMIT_AS` / `RLIMIT_FSIZE=0` / `RLIMIT_CPU`).
//! Replay starts no worker process.
pub mod bounds;
pub mod builtins;
pub mod guest;
pub mod host;
pub mod marker;
pub mod proposal;
pub mod value;
pub mod worker;

#[cfg(test)]
mod tests;

use std::process::ExitCode;

/// Hidden worker entry point flag (`--compose-worker`).
pub const WORKER_FLAG: &str = "--compose-worker";

/// Handle `--compose-worker` before normal CLI startup.
pub fn main_with(args: &[String]) -> Option<ExitCode> {
    if args.len() == 1 && args[0] == WORKER_FLAG {
        return Some(worker::run_worker());
    }
    None
}

//! A home of its own for a program a test starts (#1032): `testdir::command`.
//! `apps/writfold` and `apps/writfold-crawl` may not depend on this crate (the
//! rings), so each holds this file as `tests/own_home/mod.rs`, byte for byte;
//! `apps/writfold-agent/tests/isolation.rs` fails when one differs.
use std::ffi::OsStr;
use std::path::Path;
use std::process::Command;

/// The variables that say where a program keeps what is its operator's.
pub const OWN: [&str; 5] = [
    "HOME",
    "XDG_CONFIG_HOME",
    "XDG_STATE_HOME",
    "XDG_DATA_HOME",
    "XDG_CACHE_HOME",
];

/// An address on this machine that nothing answers.
pub const NOWHERE: &str = "http://127.0.0.1:9/v1";

/// `program`, to be started with its own HOME and XDG folders (#1032): what
/// it keeps for an operator goes beside the test binary, under `target/`,
/// never into the operator's own. Every test starts a program through this
/// (`apps/writfold-agent/tests/isolation.rs`); it may still set any of them.
pub fn command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    let exe = std::env::current_exe().ok();
    let beside = exe.as_deref().and_then(Path::parent);
    let own = beside
        .map_or_else(std::env::temp_dir, Path::to_path_buf)
        .join("own-home")
        .join(std::process::id().to_string());
    for name in OWN {
        let folder = own.join(name);
        // A folder that cannot be made shows as the program's own error.
        std::fs::create_dir_all(&folder).ok();
        command.env(name, folder);
    }
    // No test reaches a provider by oversight: one with a server names it.
    command.env("OPENAI_BASE_URL", NOWHERE);
    // Nor the KB of the session the tests are run in (#1676).
    command.env_remove("WRITFOLD_KB");
    command
}

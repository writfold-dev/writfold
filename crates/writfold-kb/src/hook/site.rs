//! `kb hook pre-tool-use` under a posture (#184), within a deadline
//! (#1272).
//!
//! Under `ask` or `deny` an event the hook cannot decide gets the
//! posture's decision with the cause: input that is not an event, no KB,
//! and an answer not ready by the deadline. Under `open` (the default)
//! such an event passes.
//!
//! The deadline (`WRITFOLD_HOOK_DEADLINE_MS`, 8 s here, below the
//! plugin's 10 s timeout) holds under every posture: a harness lets a
//! call through whose hook it had to end, so a hook that is still at
//! work at its timeout lets through what a rule refuses. At the deadline
//! the hook answers from what it has ([`crate::guard::timely`]): a rule
//! that matched and did not read its facts takes its action. Before
//! that, at [`work`], the hook's own work on the index and its reads of
//! Git end, so that it decides by itself and says what it could not
//! read. A hook that is killed or never runs is outside what the binary
//! can close.
use super::HookOutput;
use crate::guard::site::Sited;
use crate::guard::timely::{self, Had};
use crate::workspace::Workspace;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use writfold_core::site::Posture;

/// The default deadline of the decision, in milliseconds.
pub const DEADLINE_MS: u64 = 8_000;

/// The seconds after which the plugin's `PreToolUse` command ends a hook
/// that did not answer, under a closed posture (#1344): above the deadline
/// the hook holds itself to, below the host's timeout, so that the command
/// is still there to say what died. `plugins/writfold/hooks/hooks.json`
/// writes both numbers; `tests/hook_times.rs` holds them to these.
pub const KILL_AFTER_S: u64 = 9;

/// The timeout the plugin registers for the guard's hooks, in seconds. A
/// host that passes it lets the call through.
pub const HOST_TIMEOUT_S: u64 = 10;

/// How long a hook of the guard works on the index and waits for Git
/// ([`crate::index::wait::Whole::begin`]): five eighths of the deadline,
/// 5 s as it is registered. What is left is for undoing a refresh that
/// was not done, for the decision and for its lines in the logs.
pub fn work() -> std::time::Duration {
    let whole = deadline(DEADLINE_MS);
    let eighth = whole.checked_div(8);
    eighth
        .and_then(|eighth| eighth.checked_mul(5))
        .unwrap_or(whole)
}

/// The deadline: `WRITFOLD_HOOK_DEADLINE_MS`, else `default` ms.
pub fn deadline(default: u64) -> std::time::Duration {
    let ms = std::env::var("WRITFOLD_HOOK_DEADLINE_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default);
    std::time::Duration::from_millis(ms)
}

/// An event the hook could not decide, under `posture`: the posture's
/// decision, rendered; under `open`, the quiet note it always was.
pub fn undecided(posture: Posture, why: String) -> HookOutput {
    let note = format!("writfold kb hook: {why}\n");
    match posture {
        Posture::Open => HookOutput {
            stdout: String::new(),
            stderr: note,
        },
        _ => crate::guard::render(Sited::undecided(posture, why, note)),
    }
}

/// Decide one PreToolUse event within the deadline. The decision is made
/// in a thread, which tells what it has as it goes; at the deadline the
/// hook answers from that and abandons the thread (as session start's
/// brief does, #69). A refresh the thread is in then is not committed:
/// the process ends, which lets go of the index, and the next command
/// that opens it undoes what was written.
pub fn pre_tool_use(
    ws: &Workspace,
    input: &Map<String, Value>,
    (cwd, home): (&Path, Option<&Path>),
    now: i64,
    posture: Posture,
) -> HookOutput {
    let owned = (
        ws.clone(),
        input.clone(),
        cwd.to_path_buf(),
        home.map(PathBuf::from),
    );
    let (send, told) = std::sync::mpsc::channel();
    writfold_runtime::threads::spawn(move || {
        let (ws, input, cwd, home) = owned;
        let tell = |had: Had| {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a send after the deadline has no reader, by design"
            )]
            let _ = send.send(had);
        };
        let places = (cwd.as_path(), home.as_deref());
        let sited =
            crate::guard::site::decide_staged(&ws, &input, places, now, posture, Some(&tell));
        tell(Had::Decided(Box::new(sited)));
    });
    let limit = deadline(DEADLINE_MS);
    let began = std::time::Instant::now();
    let mut had = Had::Nothing;
    let why = loop {
        match told.recv_timeout(limit.saturating_sub(began.elapsed())) {
            Ok(Had::Decided(sited)) => return crate::guard::render(*sited),
            Ok(next) => had = next,
            Err(RecvTimeoutError::Timeout) => {
                break format!("the guard did not decide within {} ms", limit.as_millis());
            }
            Err(RecvTimeoutError::Disconnected) => {
                break "the guard stopped before it decided".to_owned();
            }
        }
    };
    crate::guard::render(timely::answer(had, posture, why))
}

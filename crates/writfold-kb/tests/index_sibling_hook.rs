//! A guard hook's takeover of a sibling's index (#1357): within its bounds
//! it decides on the fact itself; outside them it leaves nothing behind.
mod support;

use std::time::{Duration, Instant};
use support::sibling::{Two, append, main_only};
use support::{NOW, TestResult};
use writfold_kb::hook::{HookEnv, run as hook};
use writfold_kb::index;
use writfold_kb::index::lock::{self, Wait};
use writfold_kb::index::place::Place;
use writfold_kb::index::takeover::{self, Bounds};
use writfold_kb::workspace::GitTool;

const EVERY: &str = "schema = \"writfold-guard-rule/1\"\nid = \"shell\"\nevent = \"pre-tool-use\"\ntools = [\"Bash\"]\nrequire = [\"run.current\"]\naction = \"deny\"\ndescription = \"a shell only in a run\"\n";

/// What a hook of `event` says for a shell call, with the second tree as
/// the KB.
fn hooked(two: &Two, event: &str, name: &str) -> String {
    let input = serde_json::json!({"session_id": "s1", "cwd": two.w.code.display().to_string(),
        "hook_event_name": name, "tool_name": "Bash", "tool_input": {"command": "true"}});
    let env = HookEnv {
        home: None,
        kb: Some(two.tree.clone()),
        cwd: two.w.base.clone(),
        now: Some(NOW),
    };
    let out = hook(event, &input.to_string(), &env);
    format!("{}{}", out.stdout, out.stderr)
}

fn guarded() -> TestResult<Two> {
    let two = main_only()?;
    two.add("HEAD")?;
    let file = two.tree.join(".writfold/guards/shell.toml");
    std::fs::create_dir_all(file.parent().ok_or("a directory")?)?;
    std::fs::write(file, EVERY)?;
    Ok(two)
}

fn pointed(two: &Two) -> bool {
    two.names().iter().any(|n| n.ends_with(".current"))
}

/// The guard's hook takes the index over and decides on the fact itself,
/// at its first call.
#[test]
fn a_guard_hook_takes_a_sibling_over_and_decides() -> TestResult {
    let two = guarded()?;
    let said = hooked(&two, "pre-tool-use", "PreToolUse");
    assert!(said.contains("deny"), "{said}");
    assert!(!said.contains("cannot read the KB"), "{said}");
    assert!(pointed(&two), "{said}");
    two.equal()
}

#[test]
fn the_session_start_and_prompt_hooks_do_not_copy() -> TestResult {
    let two = guarded()?;
    hooked(&two, "session-start", "SessionStart");
    hooked(&two, "user-prompt-submit", "UserPromptSubmit");
    assert!(!pointed(&two));
    Ok(())
}

fn in_hook(two: &Two, bounds: &Bounds<'_>, probe: &dyn Fn(&str)) -> TestResult<bool> {
    let ws = two.workspace()?;
    let repo = ws.repo.as_ref().ok_or("under Git")?;
    let tool = GitTool::locate()?;
    let git = tool.admit()?;
    let place = Place::of(repo)?;
    let snapshot = index::observe(&ws, repo, &git)?;
    let taken = takeover::in_hook((&ws, repo, &git), (&place, probe), &snapshot, bounds)?;
    Ok(taken.is_some())
}

/// A sibling over the bound, a time that is over before or during the
/// copy, more files than a hook derives and a builder at work: each leaves
/// no index and nothing behind.
#[test]
fn a_guard_hook_out_of_its_bounds_leaves_nothing() -> TestResult {
    let two = guarded()?;
    let empty = |two: &Two, what: &str| {
        let mut held = two.names();
        held.retain(|n| !n.ends_with(".lock"));
        assert_eq!(held, Vec::<String>::new(), "{what}");
    };
    let large = Bounds {
        max_bytes: 1,
        ..Bounds::hook()
    };
    assert!(!in_hook(&two, &large, &|_| {})?);
    empty(&two, "over the bound");
    let over = Bounds {
        until: Some(Instant::now()),
        ..Bounds::hook()
    };
    assert!(!in_hook(&two, &over, &|_| {})?);
    empty(&two, "no time");
    let short = Bounds {
        until: Some(Instant::now() + Duration::from_millis(500)),
        ..Bounds::hook()
    };
    let slept = |step: &str| {
        if step == "copied" {
            std::thread::sleep(Duration::from_millis(600));
        }
    };
    assert!(!in_hook(&two, &short, &slept)?);
    empty(&two, "late in the copy");
    append(&two.tree, "harbor/STATUS.md", "\nChanged here.\n")?;
    let few = Bounds {
        max_derived: 0,
        ..Bounds::hook()
    };
    assert!(!in_hook(&two, &few, &|_| {})?);
    empty(&two, "too many files");
    let place = Place::of(two.workspace()?.repo.as_ref().ok_or("under Git")?)?;
    let Wait::Held(held) =
        lock::acquire(&place.build_lock(), "rebuild", Duration::ZERO, &|| false)?
    else {
        return Err("the build lock is not free".into());
    };
    assert!(!in_hook(&two, &Bounds::hook(), &|_| {})?);
    drop(held);
    empty(&two, "a builder at work");
    assert!(in_hook(&two, &Bounds::hook(), &|_| {})?);
    two.equal()
}

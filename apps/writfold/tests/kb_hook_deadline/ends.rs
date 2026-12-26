//! The Git that a hook waits for is ended with it, or by the test (#1550):
//! what session start and the prompt's lookup leave behind, which is
//! nothing, and what a killed hook leaves, which the test's guard ends.
use super::{LIFE, Result, bash, pipe, root, run, stalled::Stalled, text, writfold};
use rustix::fs::{Mode, OFlags};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

/// Session start reads Git several times in a row, the brief's on a thread
/// of its own, and the plugin ends it after 30 s (#1550). With a Git that
/// does not answer it answers within its own deadline, says what it did
/// not read and leaves no Git behind: on its index, and on a file its
/// configuration includes, which every configuration listing before a
/// read waits on too, with a current run and after a compaction.
#[cfg(target_os = "linux")]
#[test]
fn session_start_ends_what_it_reads_git_with() -> Result {
    const DEADLINE: Duration = Duration::from_secs(4);
    let cases = [
        ("index", false, "startup"),
        ("include", false, "startup"),
        ("include", true, "startup"),
        ("include", true, "compact"),
    ];
    for (hangs, with_run, source) in cases {
        let case = format!("{hangs}-{with_run}-{source}");
        let r = root(&format!("start-{case}"), "deny")?;
        let kb = r.0.join("kb");
        if with_run {
            let args = [
                "kb",
                "checkpoint",
                "--new-run",
                "--project",
                "demo",
                "--task",
                "t",
                "--note",
                "n",
            ];
            let made = run(&r, &args, &[], "")?;
            assert_eq!(made.status.code(), Some(0), "{}", text(&made.stderr));
        }
        let pipe = match hangs {
            "index" => {
                let index = kb.join(".git/index");
                fs::remove_file(&index)?;
                index
            }
            _ => {
                let included = r.0.join("included");
                let mut config = fs::OpenOptions::new()
                    .append(true)
                    .open(kb.join(".git/config"))?;
                writeln!(config, "[include]\n\tpath = {}", included.display())?;
                included
            }
        };
        let _stalled = Stalled::new(&pipe, LIFE)?;
        let millis = DEADLINE.as_millis().to_string();
        let env = [("WRITFOLD_HOOK_DEADLINE_MS", millis.as_str())];
        let event = serde_json::json!({"session_id": "s", "hook_event_name": "SessionStart",
            "source": source, "cwd": kb.display().to_string()});
        let began = Instant::now();
        let args = ["kb", "hook", "session-start"];
        let out = run(&r, &args, &env, &event.to_string())?;
        let took = began.elapsed();
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        assert!(took < DEADLINE, "{case}: {took:?}");
        let said = text(&out.stdout);
        let lines: &[&str] = match (with_run, source) {
            (_, "compact") => &["so the plan position was not read"],
            (true, _) => &[
                "Git did not answer in time, so the brief was not read",
                "so the current run and plan were not read",
            ],
            (false, _) => &["Git did not answer in time, so the brief was not read"],
        };
        for line in lines {
            assert!(said.contains(line), "{case}: {said}{}", text(&out.stderr));
        }
        assert!(!said.contains("no plan to re-inject"), "{case}: {said}");
        assert_eq!(at_work(&kb)?, Vec::new(), "{case}: Git left at work");
    }
    Ok(())
}

/// The prompt's lookup runs on a thread the hook abandons after 400 ms
/// (#1550): its Git is ended before that, so none is left.
#[cfg(target_os = "linux")]
#[test]
fn the_prompts_lookup_leaves_no_git() -> Result {
    let r = root("prompt", "deny")?;
    let kb = r.0.join("kb");
    let index = kb.join(".git/index");
    fs::remove_file(&index)?;
    let _stalled = Stalled::new(&index, LIFE)?;
    let env = [("CLAUDE_PLUGIN_OPTION_PROMPT_LOOKUP", "5")];
    let event = serde_json::json!({"session_id": "s", "hook_event_name": "UserPromptSubmit",
        "prompt": "why is inventory/assets/demo.json failing", "cwd": kb.display().to_string()});
    let args = ["kb", "hook", "user-prompt-submit"];
    let out = run(&r, &args, &env, &event.to_string())?;
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let said = text(&out.stdout);
    let answered = said.contains("not looked up") || said.contains("partial");
    assert!(answered, "{said}{}", text(&out.stderr));
    assert_eq!(at_work(&kb)?, Vec::new(), "Git left at work");
    Ok(())
}

/// The brief is waited for until the hook's own deadline, counted from
/// its start: what held the hook up before the brief comes out of the
/// wait, so a slow KB does not pass the plugin's timeout (#1550). Here the
/// self-test's stamp, read before the brief, waits for a writer past the
/// whole deadline.
#[cfg(target_os = "linux")]
#[test]
fn the_brief_is_waited_for_from_the_hooks_start() -> Result {
    let r = root("late-start", "deny")?;
    let kb = r.0.join("kb");
    let args = [
        "kb",
        "checkpoint",
        "--new-run",
        "--project",
        "demo",
        "--task",
        "t",
        "--note",
        "n",
    ];
    let made = run(&r, &args, &[], "")?;
    assert_eq!(made.status.code(), Some(0), "{}", text(&made.stderr));
    let plugin = r.0.join("plugin");
    fs::create_dir_all(plugin.join("hooks"))?;
    fs::write(plugin.join("hooks/hooks.json"), "{}")?;
    let stamp = kb.join(".git/writfold/selftest.stamp");
    fs::create_dir_all(kb.join(".git/writfold"))?;
    pipe(&stamp)?;
    let plugin = plugin.display().to_string();
    let env = [
        ("WRITFOLD_HOOK_DEADLINE_MS", "2000"),
        ("CLAUDE_PLUGIN_ROOT", plugin.as_str()),
    ];
    let event = serde_json::json!({"session_id": "s", "hook_event_name": "SessionStart",
        "source": "startup", "cwd": kb.display().to_string()});
    let mut command = writfold(&r, &["kb", "hook", "session-start"], &env);
    let mut hook = command.spawn()?;
    let mut stdin = hook.stdin.take().ok_or("stdin")?;
    stdin.write_all(event.to_string().as_bytes())?;
    drop(stdin);
    std::thread::sleep(Duration::from_millis(2500));
    // The writer leaves at once: the stamp reads as empty, and what the
    // hook writes there later is a file.
    drop(rustix::fs::open(
        &stamp,
        OFlags::WRONLY | OFlags::NONBLOCK,
        Mode::empty(),
    )?);
    fs::remove_file(&stamp)?;
    let out = hook.wait_with_output()?;
    let said = text(&out.stdout);
    for line in [
        "the brief was not read in time: run writfold kb brief",
        "so the current run and plan were not read",
    ] {
        assert!(said.contains(line), "{said}{}", text(&out.stderr));
    }
    Ok(())
}

/// The processes at work in `kb`, and what each sleeps in.
#[cfg(target_os = "linux")]
fn at_work(kb: &Path) -> Result<Vec<(u32, String)>> {
    let mut found = Vec::new();
    for entry in fs::read_dir("/proc")? {
        let entry = entry?;
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse().ok()) else {
            continue;
        };
        if fs::read_link(entry.path().join("cwd")).is_ok_and(|cwd| cwd == kb) {
            let sleeps_in = fs::read_to_string(entry.path().join("wchan")).unwrap_or_default();
            found.push((pid, sleeps_in));
        }
    }
    Ok(found)
}

/// Asks `of` until it holds, for at most 20 s.
#[cfg(target_os = "linux")]
fn until(what: &str, mut of: impl FnMut() -> Result<bool>) -> Result {
    let began = Instant::now();
    while !of()? {
        if began.elapsed() > Duration::from_secs(20) {
            return Err(format!("not within 20 s: {what}").into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

/// A hook that is killed while Git waits, as when a run is stopped, leaves
/// Git behind. The test ends it: by dropping the pipe's guard, and, for a
/// run stopped so hard that nothing is dropped, by the pipe's own life.
#[cfg(target_os = "linux")]
#[test]
fn a_git_left_by_a_killed_hook_is_ended() -> Result {
    for (name, life, dropped) in [
        ("dropped", LIFE, true),
        ("alone", Duration::from_secs(5), false),
    ] {
        let r = root(&format!("left-{name}"), "deny")?;
        let kb = r.0.join("kb");
        let index = kb.join(".git/index");
        fs::remove_file(&index)?;
        let stalled = Stalled::new(&index, life)?;
        let env = [("WRITFOLD_HOOK_DEADLINE_MS", "60000")];
        let args = ["kb", "hook", "pre-tool-use", "--posture", "open"];
        let mut hook = writfold(&r, &args, &env).spawn()?;
        let mut event = bash("git push");
        event["session_id"] = "s".into();
        event["hook_event_name"] = "PreToolUse".into();
        event["cwd"] = kb.display().to_string().into();
        let mut stdin = hook.stdin.take().ok_or("stdin")?;
        stdin.write_all(event.to_string().as_bytes())?;
        drop(stdin);
        let id = hook.id();
        let waits = |(pid, sleeps_in): &(u32, String)| *pid != id && sleeps_in.contains("partner");
        until("Git waits on the pipe", || {
            Ok(at_work(&kb)?.iter().any(waits))
        })?;
        hook.kill()?;
        hook.wait()?;
        assert!(at_work(&kb)?.iter().any(waits), "Git ended with its hook");
        match dropped {
            true => drop(stalled),
            false => std::mem::forget(stalled),
        }
        until("no Git is left", || Ok(at_work(&kb)?.is_empty()))?;
    }
    Ok(())
}

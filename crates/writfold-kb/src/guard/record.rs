//! `writfold kb guard record` (#186): what another harness calls after a
//! call ran, so the session's ledger holds it as `kb hook post-tool-use`
//! records Claude Code's. It takes the flags of `guard check` (or a
//! harness's own event through its binding) and writes one line, only
//! when a rule that applies here requires `saw:`; `--event cut` records
//! that the context was cut. It judges nothing. Exit 0 recorded or
//! nothing to record, 1 usage or a line that could not be written.
use super::check::{Args, Checked, from_flags, from_harness_result, usage};
use super::ledger;
use crate::hook::HookEnv;
use crate::workspace::discover_hooked;
use std::path::PathBuf;

const NAME: &str = "writfold kb guard record";

fn said(stdout: String, exit: u8) -> Checked {
    Checked {
        stdout,
        stderr: String::new(),
        exit,
    }
}

fn failed(why: &str) -> Checked {
    Checked {
        stdout: String::new(),
        stderr: format!("{NAME}: {why}\n"),
        exit: 1,
    }
}

/// Run the verb.
pub fn run(args: &Args, env: &HookEnv) -> Checked {
    if args.stop {
        return usage("guard record takes --event cut or a call, not --event stop");
    }
    let here = args
        .cwd
        .as_deref()
        .map_or_else(|| env.cwd.clone(), PathBuf::from);
    let ws = match discover_hooked(env.kb.as_deref(), &here) {
        Ok(ws) => ws,
        Err(e) => return failed(&e.to_string()),
    };
    let now = env.now.unwrap_or_else(crate::time::now);
    let via = format!("record:{}", args.harness.as_deref().unwrap_or("flags"));
    if args.cut {
        let Some(session) = &args.session else {
            return usage("--event cut needs --session");
        };
        return match ledger::cut_session(&ws, session, now, "reported", &via) {
            Ok(true) => said(format!("recorded: cut in session {session}\n"), 0),
            Ok(false) => said(
                format!("nothing to record: session {session} has no ledger\n"),
                0,
            ),
            Err(why) => failed(&why),
        };
    }
    let event = match &args.from_event {
        Some(text) => from_harness_result(args, text, Some(&ws)),
        None => from_flags(args),
    };
    let mut event = match event {
        Ok(event) => event,
        Err(why) => return usage(&why),
    };
    if let Some(session) = &args.session {
        event.session = Some(session.clone());
    }
    let cwd = event.cwd.as_deref().map_or(here, PathBuf::from);
    match ledger::record(&ws, &event, &cwd, now, &via) {
        Ok(true) => said(
            format!(
                "recorded: {} {}\n",
                event.kind.name(),
                event.subject.as_deref().unwrap_or(&event.tool)
            ),
            0,
        ),
        Ok(false) => said(
            "nothing to record: no guard rule here requires saw:\n".into(),
            0,
        ),
        Err(why) => failed(&why),
    }
}

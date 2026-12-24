//! A command that reads asks Git for the state of the tree once (#1228).
//! The counts are the budget: a second `status` fails here, whatever the
//! machine. One test, so that the counts are this run's own.
mod support;

use serde_json::{Value, json};
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::guard::GuardVerb;
use writfold_kb::hook::{HookEnv, run};
use writfold_kb::plan::PlanVerb;
use writfold_kb::write::Write;
use writfold_kb::write::run::{Checkpoint, NewRun};
use writfold_runtime::git::{commands_built, statuses_run};

const RULE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"published\"\nevent = \"pre-tool-use\"\ntools = [\"Edit\"]\nrequire = [\"kb.published\"]\naction = \"deny\"\n";

fn checkpoint(w: &World, new_run: Option<NewRun>, note: &str) -> TestResult<String> {
    let (said, code) = w.run(&w.request(Verb::Write(Write::Checkpoint(Checkpoint {
        run: None,
        new_run,
        note: note.into(),
        artifacts: Vec::new(),
    }))))?;
    assert_eq!(code, 0, "{said}");
    Ok(said)
}

/// The tree as Git lists it: a command that shares a look leaves it alone.
fn listed(w: &World) -> TestResult<String> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(&w.kb)
        .args(["status", "--porcelain", "--untracked-files=all"])
        .output()?;
    Ok(String::from_utf8(out.stdout)?)
}

fn statuses(w: &World, verb: Verb) -> TestResult<(u64, String)> {
    let before = statuses_run();
    let (said, _) = w.run(&w.request(verb))?;
    Ok((statuses_run() - before, said))
}

/// The statuses and Git processes of one hook event.
fn hook(w: &World, event: &str, input: &Value) -> (u64, u64, String) {
    let env = HookEnv {
        kb: Some(w.kb.clone()),
        cwd: w.kb.clone(),
        now: Some(NOW),
        home: None,
    };
    let before = (statuses_run(), commands_built());
    let out = run(event, &input.to_string(), &env);
    (
        statuses_run() - before.0,
        commands_built() - before.1,
        format!("{}{}", out.stdout, out.stderr),
    )
}

/// Session start, and a tool call without and with a rule that needs a KB
/// fact.
fn hooks(w: &World) -> TestResult {
    let start = json!({"session_id": "s1", "cwd": w.kb, "source": "startup"});
    let tree = listed(w)?;
    let (n, _, said) = hook(w, "session-start", &start);
    assert_eq!(listed(w)?, tree, "session start wrote into the tree");
    assert!(said.contains("probe"), "{said}");
    assert_eq!(n, 1, "session start: {said}");

    let call = json!({"session_id": "s1", "cwd": w.kb, "hook_event_name": "PreToolUse",
        "tool_name": "Edit", "tool_input": {"file_path": w.kb.join("lantern/x.rs")}});
    let (n, processes, said) = hook(w, "pre-tool-use", &call);
    assert_eq!((n, processes), (0, 0), "{said}");
    std::fs::create_dir_all(w.kb.join(".writfold/guards"))?;
    std::fs::write(w.kb.join(".writfold/guards/published.toml"), RULE)?;
    let (n, _, said) = hook(w, "pre-tool-use", &call);
    assert_eq!(n, 1, "rule: {said}");
    Ok(())
}

#[test]
fn one_status_for_a_command_that_reads() -> TestResult {
    let w = world(&[])?;
    let new = NewRun {
        project: "lantern".into(),
        task: "probe".into(),
        mode: None,
        key: None,
    };
    checkpoint(&w, Some(new), "first")?;

    let find = Verb::Find {
        text: "ledger".into(),
        filter: Default::default(),
        signatures: false,
    };
    let brief = Verb::Brief {
        project: None,
        all: false,
    };
    let why = Verb::Why {
        text: "ledger".into(),
        sections: Default::default(),
    };
    let reading = [
        ("find", find),
        ("why", why),
        ("brief", brief),
        ("resume", Verb::Resume { run: None }),
        (
            "plan status",
            Verb::Plan(PlanVerb::Status {
                run: None,
                repo: Some(w.kb.clone()),
                gates: true,
            }),
        ),
        (
            "gate status",
            Verb::Gate(GateVerb::Status {
                run: None,
                repo: Some(w.kb.clone()),
            }),
        ),
        ("guard status", Verb::Guard(GuardVerb::Status)),
    ];
    for (name, verb) in reading {
        let tree = listed(&w)?;
        let (n, said) = statuses(&w, verb)?;
        assert_eq!(n, 1, "{name}: {said}");
        assert_eq!(listed(&w)?, tree, "{name} wrote into the tree");
    }
    // Another repository is another tree: its state is asked too.
    let (n, said) = statuses(
        &w,
        Verb::Gate(GateVerb::Status {
            run: None,
            repo: Some(w.code.clone()),
        }),
    )?;
    assert_eq!(n, 2, "{said}");

    hooks(&w)?;

    // Nothing is carried from one command to the next: what a write put in
    // the tree is in the next answer.
    // A command that writes shares no look: it asks before and after.
    let before = statuses_run();
    checkpoint(&w, None, "second note")?;
    assert!(statuses_run() - before > 1);
    let (_, said) = statuses(&w, Verb::Resume { run: None })?;
    assert!(said.contains("second note"), "{said}");

    // `kb check` shares among its parts, and asks again where it compares
    // the index with the files.
    let (n, said) = statuses(&w, Verb::Check { scope: None })?;
    assert_eq!(n, 3, "{said}");
    Ok(())
}

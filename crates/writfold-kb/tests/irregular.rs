//! A file that is not a regular file, a pipe or a link to one, holds up no
//! verb: it is refused, or counted as one that cannot be read.
mod support;

use std::os::unix::fs::symlink;
use std::sync::mpsc;
use std::time::Duration;
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::defs::lint_flow;
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::plan::PlanVerb;

const RUN: &str = "run-20261101T090000Z-a1b2c3";

/// What `call` gives, which it must give at once: a call that waits is left
/// behind and ends with the test.
fn at_once<T: Send + 'static>(
    call: impl FnOnce() -> T + Send + 'static,
) -> Result<T, mpsc::RecvTimeoutError> {
    let (send, said) = mpsc::channel();
    std::thread::spawn(move || send.send(call()));
    said.recv_timeout(Duration::from_secs(20))
}

/// A world with `pipe` in the KB.
fn piped() -> TestResult<World> {
    let w = world(&[])?;
    let made = writfold_runtime::testdir::command("mkfifo")
        .arg(w.kb.join("pipe"))
        .status()?;
    assert!(made.success(), "mkfifo");
    Ok(w)
}

fn set(w: &World, from: &str) -> TestResult<Result<String, String>> {
    let mut request = w.request(Verb::Plan(PlanVerb::Set {
        template: None,
        from: Some(w.kb.join(from)),
        run: Some(RUN.to_owned()),
        repo: Some(w.code.clone()),
    }));
    request.cwd = w.kb.clone();
    Ok(at_once(move || {
        writfold_kb::run(&request)
            .map(|out| out.text)
            .map_err(|why| why.to_string())
    })?)
}

#[test]
fn a_template_from_a_pipe_is_refused() -> TestResult {
    let w = piped()?;
    symlink("pipe", w.kb.join("link"))?;
    for from in ["pipe", "link"] {
        let why = set(&w, from)?.err().ok_or("a template came of a pipe")?;
        assert!(why.contains("not a regular file"), "{why}");
    }
    Ok(())
}

#[test]
fn a_record_or_instructions_file_that_leads_to_a_pipe_holds_up_nothing() -> TestResult {
    let w = piped()?;
    symlink("pipe", w.kb.join("AGENTS.md"))?;
    let (kb, code) = (w.kb.clone(), w.code.clone());
    let found = at_once(move || lint_flow::texts(&kb, &kb, Some(&code)).len())?;
    assert_eq!(found, 0);
    // A verb that reads the index reads the record files, links followed.
    let said = set(&w, "AGENTS.md")?;
    let why = said.err().ok_or("a template came of a pipe")?;
    assert!(why.contains("not a regular file"), "{why}");
    let said = at_once({
        let request = w.request(Verb::Plan(PlanVerb::Status {
            gates: false,
            run: Some(RUN.to_owned()),
            repo: Some(w.code.clone()),
        }));
        move || {
            writfold_kb::run(&request)
                .map(|out| out.text)
                .map_err(|why| why.to_string())
        }
    })?;
    assert!(said.is_ok(), "{said:?}");
    Ok(())
}

#[test]
fn a_linked_instructions_file_is_read_through_the_link() -> TestResult {
    let w = world(&[])?;
    std::fs::write(
        w.kb.join("AGENTS.md"),
        format!("{}\nby hand\n", "<!-- writfold flow -->"),
    )?;
    symlink("AGENTS.md", w.kb.join("CLAUDE.md"))?;
    assert_eq!(lint_flow::texts(&w.kb, &w.kb, None).len(), 2);
    Ok(())
}

/// Each definition of `deliveries/`, `flows/` and `catalogs/` as a pipe:
/// the verbs that read them answer, or refuse.
#[test]
fn a_definition_that_is_a_pipe_holds_up_no_verb() -> TestResult {
    let mut held = Vec::new();
    for at in [
        "deliveries/guard.toml",
        "deliveries/deny-internal.toml",
        "deliveries/handoff.toml",
        "deliveries/prose-plain.toml",
        "deliveries/vale-plain.toml",
        "flows/review.toml",
        "catalogs/services.toml",
    ] {
        let w = world(&[])?;
        let file = w.kb.join(".writfold").join(at);
        std::fs::create_dir_all(file.parent().ok_or("no folder")?)?;
        let made = writfold_runtime::testdir::command("mkfifo")
            .arg(&file)
            .status()?;
        assert!(made.success(), "mkfifo");
        for (name, verb) in verbs() {
            let mut request = w.request(verb);
            request.cwd = w.kb.clone();
            let call = move || writfold_kb::run(&request).map(drop).map_err(drop);
            if at_once(call).is_err() {
                held.push(format!("{name} on {at}"));
            }
        }
    }
    assert!(held.is_empty(), "{held:#?}");
    Ok(())
}

fn verbs() -> [(&'static str, Verb); 4] {
    let lint = Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
    };
    let modes = Verb::Deliver(DeliverVerb::Modes { mode: None });
    [
        ("lint", lint),
        ("policy", Verb::Policy),
        ("check", Verb::Check { scope: None }),
        ("deliver modes", modes),
    ]
}

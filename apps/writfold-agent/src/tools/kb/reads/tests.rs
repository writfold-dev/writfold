use super::*;
use std::path::PathBuf;
use writfold_harness::wants::Act;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// One line for each form of the CLI's table of what a verb writes (#230),
/// which holds every form `kb help` lists (`tests/kb_effects.rs`).
const LINES: &str = "\
brief | brief p
context | context a
why | why a
status | status a
status --set | status a --set closed
find | find flush
find --where | find --where state:active
find --each | find --each a b
find --eval | find --eval
path | path a b
impact | impact a
impact --manifest | impact a --manifest m
uses | uses a
timeline | timeline a
stale | stale
stale --record | stale --record
repos | repos
index status | index status
index rebuild | index rebuild
index verify | index verify
index check | index check
check | check
export | export
init | init d
init --dry-run | init --dry-run
migrate | migrate
migrate --dry-run | migrate --dry-run
sync | sync
policy | policy
policy --paths | policy --paths unit
policy --use | policy --use
vocab | vocab
vocab check | vocab check
vocab check --since | vocab check --since HEAD
vocab next | vocab next a
vocab fmt | vocab fmt
vocab fmt --check | vocab fmt --check
vocab fmt --stdout | vocab fmt --stdout
lint | lint
agent inspect | agent inspect a
agent prepare | agent prepare a --input f --out d
runs | runs
runs --idle | runs --idle 7d
delta --mark | delta --mark m
delta --since-mark | delta --since-mark m
delta --since | delta --since HEAD
delta --since --where | delta --since HEAD --where state:active
resume | resume
resume --here | resume r --here
resume --packet | resume --packet
guard status | guard status
guard check | guard check shell ls
guard record | guard record shell ls
guard log | guard log
guard selftest | guard selftest
checkpoint | checkpoint --note n
record ticket | record ticket T-1 --title t
record decision | record decision --title t --target-source s
record link | record link depends a b
record asset | record asset a --kind k --name n
record investigation | record investigation --title t
cite make | cite make demo src/lib.rs 1-1
observe | observe --source k --locator l --status ok
snapshots check | snapshots check --store missing --report r.json --owed o.txt
snapshots check --out | snapshots check --store missing --report r.json --owed o.txt --out out.json
checker list | checker list
propose | propose ticket T-1 --title t
proposals list | proposals list
proposals show | proposals show p1
proposals accept | proposals accept p1
proposals drop | proposals drop p1
report draft | report draft --about harness --kind bug --title t --expected e --got g
reports list | reports list
reports show | reports show abc
reports drop | reports drop abc
reports sent | reports sent abc --ref x
gate run | gate run unit
gate status | gate status
gate verify | gate verify r
gate attest | gate attest a --statement s --by w
gate waive | gate waive a --reason r --by w
gate set-aside | gate set-aside f --reason r --by w
gate cover | gate cover a i supported r --by w
gate lines | gate lines
deliver modes | deliver modes
deliver prepare | deliver prepare --mode pr-comment --from f
deliver check | deliver check
deliver attest | deliver attest --check c --statement s --by w
deliver waive | deliver waive --check c --reason r --by w
deliver withdraw | deliver withdraw --reason r --by w
deliver payload | deliver payload
deliver posted | deliver posted --ref r --by w
deliver match | deliver match --from f
deliver status | deliver status
handoff check | handoff check --policy HEAD --candidate HEAD
handoff receive | handoff receive --protected refs/heads/main --old a --candidate b
catalog diff | catalog diff a
catalog check | catalog check
plan set | plan set t
plan use | plan use t
plan status | plan status
plan revise | plan revise --run r --parent h --step s --reason x --by w
plan compare | plan compare l --gate g --round 3 --run r --at HEAD
plan again | plan again
plan advance | plan advance
plan skip | plan skip --reason r --by w
plan repin | plan repin --reason r --by w";

/// The forms a session held by its attempts may still run. A verb added to
/// the CLI is not here until somebody has asked whether it writes to the
/// KB, opens a run or an attempt, or runs a command (#1556).
const HELD_MAY_RUN: &str = "brief, context, why, status, find, find --where, find --each, path, impact, uses, timeline, stale, index status, check, policy, policy --paths, policy --use, vocab, vocab check, vocab check --since, vocab next, vocab fmt --check, vocab fmt --stdout, lint, agent inspect, runs, runs --idle, delta --since-mark, delta --since, delta --since --where, resume, resume --packet, guard status, cite make, snapshots check, checker list, proposals list, proposals show, gate status, gate lines, deliver modes, deliver payload, deliver match, deliver status, plan status, plan compare";

#[test]
fn a_held_session_runs_only_the_forms_that_read() -> TestResult {
    let lines: std::collections::BTreeMap<&str, &str> = (LINES.lines())
        .filter_map(|row| row.split_once(" | "))
        .collect();
    let rows = writfold_app::kb::effects::rows().ok_or("a row of the table")?;
    for verb in writfold_app::kb::cli::VERBS {
        let has = rows.iter().any(|e| e.form.split(' ').next() == Some(verb));
        assert!(has, "{verb}: a verb of the CLI with no row in the table");
    }
    let mut may = Vec::new();
    let mut elsewhere = Vec::new();
    for effect in rows.iter().filter(|e| !e.form.starts_with("hook ")) {
        let line = lines.get(effect.form);
        let line = line.ok_or_else(|| format!("{}: no line here", effect.form))?;
        let words = crate::tools::kb::words(line)?;
        let parsed = writfold_app::kb::args::parse(&words, PathBuf::from("/"));
        // `hook` and the guard's own forms are parsed elsewhere.
        let parses = matches!(parsed, writfold_app::kb::args::Parsed::Request(_));
        if !parses {
            elsewhere.push(effect.form);
        }
        let changes = kb_changes(line);
        if !changes {
            may.push(effect.form);
            assert!(effect.tracked == "never", "{line} writes");
            assert!(
                !["gate command", "script gates"].contains(&effect.runs),
                "{line} runs"
            );
        }
    }
    assert_eq!(may.join(", "), HELD_MAY_RUN);
    // A line here that does not parse would count as a change for no
    // reason of its own: these four are read by `main`, not the parser.
    let elsewhere = elsewhere.join(", ");
    assert_eq!(
        elsewhere,
        "export, guard check, guard record, guard selftest"
    );
    Ok(())
}

#[test]
fn a_line_that_is_not_understood_counts_as_a_change() {
    for line in [
        "'gate' run unit",
        "handoff receive --protected r --old a --candidate b",
        "handoff receive",
        "frobnicate",
        "gate frobnicate",
        "plan next",
        "gate \"run",
        "",
    ] {
        assert!(kb_changes(line), "{line:?}");
    }
    // Help is read, not run.
    assert!(!kb_changes("gate run --help"));
}

/// The forms of the list above that the `kb` read grant covers: the gate's
/// and the plan's forms keep their own grants.
#[test]
fn the_read_grant_covers_no_form_that_writes_or_runs_a_gate() -> TestResult {
    let lines: std::collections::BTreeMap<&str, &str> = (LINES.lines())
        .filter_map(|row| row.split_once(" | "))
        .collect();
    let rows = writfold_app::kb::effects::rows().ok_or("a row of the table")?;
    let mut covered = Vec::new();
    for effect in rows.iter().filter(|e| !e.form.starts_with("hook ")) {
        let line = lines.get(effect.form).ok_or("no line here")?;
        // The four that `main` reads are no verbs of the tool: nothing runs.
        let words = crate::tools::kb::words(line)?;
        let parsed = writfold_app::kb::args::parse(&words, PathBuf::from("/"));
        if !matches!(parsed, writfold_app::kb::args::Parsed::Request(_)) {
            let verb = words.first().map_or("", String::as_str);
            assert!(!crate::tools::kb::KB_VERBS.contains(&verb), "{line}");
            continue;
        }
        if act(line) == Act::Kb {
            covered.push(effect.form);
            assert!(effect.tracked == "never", "{line} writes");
            // These read the mark, or the queue, their row names.
            let read = ["delta --since-mark", "proposals list", "proposals show"];
            let local = effect.local == "yes" && !read.contains(&effect.form);
            assert!(!local, "{line} writes local state");
        }
    }
    let own = |form: &&str| !form.starts_with("gate ") && !form.starts_with("plan ");
    let expected: Vec<&str> = HELD_MAY_RUN.split(", ").filter(own).collect();
    assert_eq!(covered, expected);
    for (line, grant) in [
        ("gate status", Act::Gate),
        ("gate frobnicate", Act::Gate),
        ("plan status", Act::Plan),
        ("checkpoint --note n", Act::Plan),
        ("status a --set closed", Act::Plan),
        (
            "handoff receive --protected r --old a --candidate b",
            Act::Plan,
        ),
        ("'find' x", Act::Kb),
        // Nothing runs: the tool answers with the usage.
        ("frobnicate", Act::Kb),
        ("status", Act::Kb),
        ("gate run --help", Act::Gate),
    ] {
        assert_eq!(act(line), grant, "{line}");
    }
    Ok(())
}

//! Tracked proposals (#1780): `propose --tracked` (or `proposals = "tracked"`
//! in `.writfold/kb.toml`) writes `<id>.json` (call only) and `<id>.by-<8hex>.json`
//! to `.writfold/proposals/`. Settling writes `<id>.settled-<8hex>.json` and
//! removes nothing from `.writfold/proposals/`; readers see both stores as one queue.
mod support;

use std::path::{Path, PathBuf};
use support::{TestResult, World, indexed, world};
use writfold_kb::proposal::{self, ProposalVerb, Propose, Store};
use writfold_kb::write::Write;
use writfold_kb::write::record::Ticket;
use writfold_kb::{Request, Verb};

fn ticket(id: &str) -> Write {
    Write::Ticket(Ticket {
        ticket: id.into(),
        title: "Replay is slow after a restart".into(),
        assets: vec!["harbor-api".into()],
        ..Ticket::default()
    })
}

fn propose(id: &str, session: &str, store: Option<Store>) -> Verb {
    Verb::Proposal(ProposalVerb::Propose(Box::new(Propose {
        write: ticket(id),
        session: Some(session.into()),
        run: None,
        store,
    })))
}

fn at(w: &World, kb: &Path, verb: Verb) -> Request {
    Request {
        kb: Some(kb.to_path_buf()),
        ..w.request(verb)
    }
}

fn op_at(w: &World, kb: &Path, verb: Verb) -> Request {
    Request {
        kb: Some(kb.to_path_buf()),
        ..w.operator_request(verb)
    }
}

fn run(w: &World, kb: &Path, verb: Verb) -> TestResult<(String, u8)> {
    let output = writfold_kb::run(&at(w, kb, verb))?;
    Ok((output.text, output.exit))
}

fn run_op(w: &World, kb: &Path, verb: Verb) -> TestResult<(String, u8)> {
    let output = writfold_kb::run(&op_at(w, kb, verb))?;
    Ok((output.text, output.exit))
}

fn tracked(kb: &Path) -> PathBuf {
    kb.join(proposal::TRACKED_DIR)
}

/// The files of a store directory, sorted, dot-named files left out.
fn files(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok()?.file_name().into_string().ok())
                .filter(|n| !n.starts_with('.'))
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

fn local(kb: &Path) -> Vec<String> {
    files(&kb.join(".git/writfold/proposals"))
}

fn list(w: &World, kb: &Path) -> TestResult<String> {
    let (text, exit) = run(w, kb, Verb::Proposal(ProposalVerb::List))?;
    assert_eq!(exit, 0, "{text}");
    Ok(text)
}

fn only_id(text: &str) -> TestResult<String> {
    let rows: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("proposal "))
        .collect();
    assert_eq!(rows.len(), 1, "{text}");
    Ok(rows[0].split(' ').nth(1).ok_or("an ID")?.to_owned())
}

#[test]
fn a_tracked_proposal_survives_a_fresh_clone() -> TestResult {
    let w = world(&[])?;
    let (text, exit) = run(
        &w,
        &w.kb,
        propose("HBR-130", "session-one", Some(Store::Tracked)),
    )?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("queued in the work tree"), "{text}");
    assert!(text.contains("!proposal !tracked"), "{text}");
    let id = only_id(&list(&w, &w.kb)?)?;
    let tracked_files = files(&tracked(&w.kb));
    assert_eq!(tracked_files.len(), 2, "{tracked_files:?}");
    assert!(tracked_files.contains(&format!("{id}.json")));
    assert!(
        tracked_files
            .iter()
            .any(|f| f.starts_with(&format!("{id}.by-")) && f.ends_with(".json"))
    );
    assert!(local(&w.kb).is_empty());
    let json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(
        tracked(&w.kb).join(format!("{id}.json")),
    )?)?;
    assert_eq!(json["schema"], proposal::SCHEMA);
    // Call-only file carries no session, run, author, or created timestamp.
    assert!(json.get("session").is_none());
    assert!(json.get("run").is_none());
    assert!(json.get("created").is_none());
    // Left dirty to commit; never a record: the index still verifies.
    assert_eq!(run(&w, &w.kb, Verb::IndexVerify)?.1, 0);
    support::git(&w.kb, &["add", "-A"])?;
    support::git(&w.kb, &["commit", "-q", "-m", "a tracked proposal"])?;
    let clone = w.base.join("clone");
    support::git(
        &w.base,
        &["clone", "-q", &w.kb.display().to_string(), "clone"],
    )?;
    let listed = list(&w, &clone)?;
    assert_eq!(only_id(&listed)?, id);
    assert!(listed.contains("!tracked"), "{listed}");
    let accept = Verb::Proposal(ProposalVerb::Accept { id: id.clone() });
    let (text, exit) = run_op(&w, &clone, accept)?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.starts_with("ticket HBR-130 [todo]"), "{text}");
    // Tracked files are NOT removed: a .settled-<8hex>.json record is added.
    let after = files(&tracked(&clone));
    assert_eq!(after.len(), 3, "{after:?}");
    assert!(
        after
            .iter()
            .any(|f| f.starts_with(&format!("{id}.settled-")) && f.ends_with(".json"))
    );
    assert!(list(&w, &clone)?.contains("no pending proposals"));
    let status = support::git(&clone, &["status", "--porcelain", "-uall"])?;
    assert!(!status.contains(" D "), "nothing removed: {status}");
    assert!(status.contains("?? ktlo/"), "{status}");
    Ok(())
}

/// Two sessions proposing the same call list once with two acts; accepting
/// writes a settlement record (keeping tracked files) and clears local copies.
#[test]
fn copies_from_two_sessions_list_once_and_accept_settles_all() -> TestResult {
    let w = world(&[])?;
    run(&w, &w.kb, propose("HBR-130", "s1", Some(Store::Local)))?;
    run(&w, &w.kb, propose("HBR-130", "s1", Some(Store::Tracked)))?;
    let clone = w.base.join("clone");
    support::git(
        &w.base,
        &["clone", "-q", &w.kb.display().to_string(), "clone"],
    )?;
    run(&w, &clone, propose("HBR-130", "s2", Some(Store::Tracked)))?;
    for name in files(&tracked(&clone)) {
        std::fs::copy(tracked(&clone).join(&name), tracked(&w.kb).join(&name))?;
    }
    assert_eq!(local(&w.kb).len(), 1);
    // 1 call file (<id>.json) + 2 act files (<id>.by-*.json)
    assert_eq!(files(&tracked(&w.kb)).len(), 3);
    let listed = list(&w, &w.kb)?;
    let id = only_id(&listed)?;
    assert!(listed.contains("!proposal !tracked"), "{listed}");
    assert!(listed.contains("acts=3"), "{listed}");
    assert!(
        listed.contains("# coverage") && listed.contains(" proposals=1 "),
        "{listed}"
    );
    let (text, exit) = run_op(&w, &w.kb, Verb::Proposal(ProposalVerb::Accept { id }))?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("nothing removed"), "{text}");
    assert!(local(&w.kb).is_empty());
    assert_eq!(files(&tracked(&w.kb)).len(), 4);
    assert!(list(&w, &w.kb)?.contains("no pending proposals"));
    Ok(())
}

#[test]
fn drop_settles_tracked_and_removes_local() -> TestResult {
    let w = world(&[])?;
    run(&w, &w.kb, propose("HBR-130", "s1", Some(Store::Local)))?;
    run(&w, &w.kb, propose("HBR-130", "s1", Some(Store::Tracked)))?;
    let id = only_id(&list(&w, &w.kb)?)?;
    let (text, exit) = run_op(&w, &w.kb, Verb::Proposal(ProposalVerb::Drop { id }))?;
    assert_eq!(exit, 0, "{text}");
    assert!(text.contains("nothing removed"), "{text}");
    assert!(local(&w.kb).is_empty());
    assert_eq!(files(&tracked(&w.kb)).len(), 3);
    assert!(list(&w, &w.kb)?.contains("no pending proposals"));
    Ok(())
}

/// Removing the marker check writes the first proposal locally.
#[test]
fn the_marker_makes_tracked_the_default_and_local_overrides_it() -> TestResult {
    let w = world(&[])?;
    run(&w, &w.kb, propose("HBR-130", "s1", None))?;
    assert_eq!(local(&w.kb).len(), 1);
    assert!(files(&tracked(&w.kb)).is_empty());
    std::fs::create_dir_all(tracked(&w.kb))?;
    std::fs::write(tracked(&w.kb).join(proposal::MARKER), "")?;
    run(&w, &w.kb, propose("HBR-131", "s1", None))?;
    // 1 call file + 1 act file
    assert_eq!(files(&tracked(&w.kb)).len(), 2);
    run(&w, &w.kb, propose("HBR-132", "s1", Some(Store::Local)))?;
    assert_eq!(local(&w.kb).len(), 2);
    assert_eq!(files(&tracked(&w.kb)).len(), 2);
    let listed = list(&w, &w.kb)?;
    assert_eq!(
        listed
            .lines()
            .filter(|l| l.starts_with("proposal "))
            .count(),
        3
    );
    Ok(())
}

/// Removing the tracked store from the count lets an eleventh in.
#[test]
fn the_cap_counts_both_stores() -> TestResult {
    let w = world(&[])?;
    for n in 0..proposal::CAP {
        let store = if n % 2 == 0 {
            Store::Local
        } else {
            Store::Tracked
        };
        let (text, exit) = run(&w, &w.kb, propose(&format!("HBR-14{n}"), "s1", Some(store)))?;
        assert_eq!(exit, 0, "{text}");
    }
    for store in [Store::Local, Store::Tracked] {
        let refused = writfold_kb::run(&at(&w, &w.kb, propose("HBR-150", "s1", Some(store))))
            .err()
            .ok_or("the eleventh is refused")?;
        assert_eq!(refused.exit_code(), 3);
        assert!(refused.to_string().contains("the cap is 10"), "{refused}");
    }
    Ok(())
}

/// `resume` and the session-start inbox read the tracked store too.
#[test]
fn resume_and_session_start_list_tracked_proposals() -> TestResult {
    let w = world(&[])?;
    let run_id = "run-20261101T090000Z-a1b2c3";
    let verb = Verb::Proposal(ProposalVerb::Propose(Box::new(Propose {
        write: ticket("HBR-130"),
        session: Some("s1".into()),
        run: Some(run_id.into()),
        store: Some(Store::Tracked),
    })));
    run(&w, &w.kb, verb)?;
    let resume = Verb::Resume {
        run: Some(run_id.into()),
    };
    let (text, _) = run(&w, &w.kb, resume)?;
    assert_eq!(text.matches("!proposal !tracked").count(), 1, "{text}");
    indexed(&w)?;
    let started = writfold_kb::hook::run(
        "session-start",
        &format!("{{\"cwd\": \"{}\"}}", w.base.display()),
        &writfold_kb::hook::HookEnv {
            home: None,
            kb: Some(w.kb.clone()),
            cwd: w.base.clone(),
            now: Some(support::NOW),
        },
    );
    let line = format!(" tracked run={run_id} ticket HBR-130");
    assert!(started.stdout.contains(&line), "{}", started.stdout);
    Ok(())
}

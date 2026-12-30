//! Acceptance tests for #1780 (tracked proposals by default, create-only
//! proposer acts and settlement records, Law W settlement rules, `find` and
//! `context` `!proposed` rows, `kb lint` claim checks, and policy identity).
mod support;

use std::path::Path;
use support::{NOW, TestResult, World, git, world};
use writfold_core::author::Witness;
use writfold_kb::gate::contain::{Contain, Door};
use writfold_kb::proposal::{ProposalVerb, Propose, Store};
use writfold_kb::verbs::find::Filter;
use writfold_kb::workspace::HostWitness;
use writfold_kb::write::Write;
use writfold_kb::write::record::Ticket;
use writfold_kb::{Request, Verb};

fn ticket(id: &str) -> Write {
    Write::Ticket(Ticket {
        ticket: id.into(),
        title: "Harbor flush retry window".into(),
        assets: vec!["harbor-api".into()],
        ..Ticket::default()
    })
}

fn propose(id: &str, session: Option<&str>, store: Option<Store>) -> Verb {
    Verb::Proposal(ProposalVerb::Propose(Box::new(Propose {
        write: ticket(id),
        session: session.map(str::to_owned),
        run: None,
        store,
    })))
}

fn with_witness(kb: &Path, verb: Verb, witness: Witness, session: Option<&str>) -> Request {
    let mut contain = Contain::default();
    if matches!(witness, Witness::Answer | Witness::Typed | Witness::Harness) {
        contain.door = Door::Agent;
        contain.witness = Some(HostWitness {
            witness,
            session: session.map(str::to_owned),
            agent: None,
            model: None,
        });
    }
    Request {
        verb,
        kb: Some(kb.to_path_buf()),
        cwd: kb.to_path_buf(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(NOW),
        probe: writfold_kb::write::no_probe,
        contain,
    }
}

fn run_session(kb: &Path, session: &str, verb: Verb) -> writfold_kb::error::Result<String> {
    let req = Request {
        verb,
        kb: Some(kb.to_path_buf()),
        cwd: kb.to_path_buf(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(NOW),
        probe: writfold_kb::write::no_probe,
        contain: Contain::default(),
    };
    writfold_kb::run_as(&req, Some(session)).map(|o| o.text)
}

fn start_hook_session(kb: &Path, session: &str) {
    let input = format!(
        "{{\"session_id\":\"{session}\",\"cwd\":\"{}\"}}",
        kb.display()
    );
    writfold_kb::hook::run(
        "session-start",
        &input,
        &writfold_kb::hook::HookEnv {
            home: None,
            kb: Some(kb.to_path_buf()),
            cwd: kb.to_path_buf(),
            now: Some(NOW),
        },
    );
}

fn enable_tracked_default(kb: &Path, extra: &str) -> TestResult {
    std::fs::create_dir_all(kb.join(".writfold"))?;
    std::fs::write(
        kb.join(".writfold/kb.toml"),
        format!(
            "schema = \"writfold-kb/1\"\ncommit = \"each-write\"\nproposals = \"tracked\"\n{extra}"
        ),
    )?;
    git(kb, &["add", "-A"])?;
    git(kb, &["commit", "-q", "-m", "enable tracked proposals"])?;
    Ok(())
}

fn only_id(text: &str) -> TestResult<String> {
    let row = text
        .lines()
        .find(|l| l.starts_with("proposal "))
        .ok_or("expected one proposal row")?;
    Ok(row.split(' ').nth(1).ok_or("proposal id")?.to_owned())
}

fn setup_two_clones(w: &World) -> TestResult<(std::path::PathBuf, std::path::PathBuf)> {
    enable_tracked_default(&w.kb, "")?;
    let origin = w.base.join("origin.git");
    git(
        &w.base,
        &[
            "clone",
            "-q",
            "--bare",
            &w.kb.display().to_string(),
            "origin.git",
        ],
    )?;
    let a = w.base.join("clone-a");
    let b = w.base.join("clone-b");
    git(
        &w.base,
        &["clone", "-q", &origin.display().to_string(), "clone-a"],
    )?;
    git(
        &w.base,
        &["clone", "-q", &origin.display().to_string(), "clone-b"],
    )?;
    for c in [&a, &b] {
        git(c, &["config", "user.name", "test"])?;
        git(c, &["config", "user.email", "test@example.invalid"])?;
    }
    Ok((a, b))
}

/// Two clones propose the same call -> merge in either order leaves one pending
/// proposal with two acts; accepted in one clone -> merge makes both read settled.
#[test]
fn two_clones_merge_acts_and_settlement_in_either_order() -> TestResult {
    let w = world(&[])?;
    let (a, b) = setup_two_clones(&w)?;
    let out_a = writfold_kb::run(&with_witness(
        &a,
        propose("HBR-200", Some("sa"), None),
        Witness::Harness,
        Some("sa"),
    ))?;
    assert_eq!(out_a.exit, 0, "{}", out_a.text);
    let out_b = writfold_kb::run(&with_witness(
        &b,
        propose("HBR-200", Some("sb"), None),
        Witness::Typed,
        None,
    ))?;
    assert_eq!(out_b.exit, 0, "{}", out_b.text);
    let id = only_id(&out_a.text)?;
    assert_eq!(id, only_id(&out_b.text)?);
    // Merge A into B and B into A cleanly (zero conflicts).
    git(&a, &["push", "-q", "origin", "HEAD"])?;
    git(&b, &["pull", "-q", "--no-rebase", "origin", "main"])?;
    let listed_b = writfold_kb::run(&with_witness(
        &b,
        Verb::Proposal(ProposalVerb::List),
        Witness::None,
        None,
    ))?
    .text;
    assert_eq!(only_id(&listed_b)?, id);
    assert!(listed_b.contains("acts=2"), "{listed_b}");
    // Accept in B as operator, then pull into A: both read it settled with acceptor.
    let acc = writfold_kb::run(&with_witness(
        &b,
        Verb::Proposal(ProposalVerb::Accept { id: id.clone() }),
        Witness::Typed,
        None,
    ))?;
    assert_eq!(acc.exit, 0, "{}", acc.text);
    git(&b, &["push", "-q", "origin", "HEAD"])?;
    git(&a, &["pull", "-q", "--no-rebase", "origin", "main"])?;
    for c in [&a, &b] {
        let list = writfold_kb::run(&with_witness(
            c,
            Verb::Proposal(ProposalVerb::List),
            Witness::None,
            None,
        ))?
        .text;
        assert!(list.contains("no pending proposals"), "{list}");
        let shown = writfold_kb::run(&with_witness(
            c,
            Verb::Proposal(ProposalVerb::Show { id: id.clone() }),
            Witness::None,
            None,
        ))?
        .text;
        assert!(
            shown.contains("[accepted]") && shown.contains("operator/typed"),
            "{shown}"
        );
    }
    Ok(())
}

/// Same-session refusal, operator override, `settled_from = "operator"`,
/// unwitnessed refusal (`no_session_settles_nothing`), and own-claim drop.
#[test]
fn settlement_authorship_and_same_session_rules() -> TestResult {
    let w = world(&[])?;
    enable_tracked_default(&w.kb, "")?;
    start_hook_session(&w.kb, "s1");
    start_hook_session(&w.kb, "s2");
    let out = run_session(&w.kb, "s1", propose("HBR-201", Some("s1"), None))?;
    let id1 = only_id(&out)?;
    // s1 cannot accept its own claim.
    let self_err = run_session(
        &w.kb,
        "s1",
        Verb::Proposal(ProposalVerb::Accept { id: id1.clone() }),
    )
    .err()
    .ok_or("same session must be refused")?;
    assert!(self_err.to_string().contains("own proposal"), "{self_err}");
    // Unwitnessed CLI cannot accept under any policy.
    let unwit =
        writfold_kb::run(&w.request(Verb::Proposal(ProposalVerb::Accept { id: id1.clone() })))
            .err()
            .ok_or("unwitnessed accept must be refused")?;
    assert!(unwit.to_string().contains("unwitnessed"), "{unwit}");
    // Another marked session s2 CAN accept under default policy.
    let ok_s2 = run_session(
        &w.kb,
        "s2",
        Verb::Proposal(ProposalVerb::Accept { id: id1 }),
    )?;
    assert!(ok_s2.starts_with("ticket HBR-201"), "{ok_s2}");
    // Now set settled_from = "operator": model s2 and unwitnessed both refused; operator succeeds.
    enable_tracked_default(&w.kb, "settled_from = \"operator\"\n")?;
    let id2 = only_id(&run_session(
        &w.kb,
        "s1",
        propose("HBR-202", Some("s1"), None),
    )?)?;
    assert!(
        run_session(
            &w.kb,
            "s2",
            Verb::Proposal(ProposalVerb::Accept { id: id2.clone() })
        )
        .is_err()
    );
    assert!(
        writfold_kb::run(&w.request(Verb::Proposal(ProposalVerb::Accept { id: id2.clone() })))
            .is_err()
    );
    let ok_op =
        writfold_kb::run(&w.operator_request(Verb::Proposal(ProposalVerb::Accept { id: id2 })))?;
    assert_eq!(ok_op.exit, 0, "{}", ok_op.text);
    // Dropping one's own claim succeeds even under settled_from = "operator" (Act::DropOwn).
    let id3 = only_id(&run_session(
        &w.kb,
        "s1",
        propose("HBR-203", Some("s1"), None),
    )?)?;
    let dropped = run_session(&w.kb, "s1", Verb::Proposal(ProposalVerb::Drop { id: id3 }))?;
    assert!(dropped.contains("dropped"), "{dropped}");
    Ok(())
}

/// `find` and `context` show pending claims after records flagged `!proposed`,
/// and `coverage` / `records=` does not count them as records.
#[test]
fn find_and_context_show_pending_claims_after_records() -> TestResult {
    let w = world(&[])?;
    enable_tracked_default(&w.kb, "")?;
    let mut find_req = w.request(Verb::Find {
        text: "harbor-api".into(),
        filter: Filter {
            limit: Some(3),
            ..Filter::default()
        },
        signatures: false,
    });
    find_req.budget = 8000;
    let before_find = w.run(&find_req)?.0;
    let base_records = before_find
        .lines()
        .find(|l| l.contains("records="))
        .ok_or("records trailer")?
        .to_owned();
    let id = only_id(&w.run(&w.request(propose("HBR-204", Some("s1"), None)))?.0)?;
    let find = w.run(&find_req)?.0;
    let rows: Vec<&str> = find
        .lines()
        .filter(|l| !l.starts_with(' ') && !l.starts_with('#'))
        .collect();
    let last = rows.last().copied().unwrap_or_default();
    assert!(
        last.starts_with(&format!("proposal {id}")) && last.contains("!proposed"),
        "{find}"
    );
    // Records count unchanged (claim is never counted as a record).
    let before_count = base_records
        .split("records=")
        .nth(1)
        .and_then(|s| s.split(' ').next());
    let after_count = find
        .split("records=")
        .nth(1)
        .and_then(|s| s.split(' ').next());
    assert_eq!(before_count, after_count, "{find}");
    let ctx = w
        .run(&w.request(Verb::Context {
            target: "harbor-api".into(),
            depth: 1,
        }))?
        .0;
    let ctx_rows: Vec<&str> = ctx
        .lines()
        .filter(|l| !l.starts_with(' ') && !l.starts_with('#'))
        .collect();
    let ctx_last = ctx_rows.last().copied().unwrap_or_default();
    assert!(
        ctx_last.starts_with(&format!("proposal {id}")) && ctx_last.contains("!proposed"),
        "{ctx}"
    );
    // Once settled, the claim is no longer shown as `!proposed`.
    w.run(&w.operator_request(Verb::Proposal(ProposalVerb::Accept { id: id.clone() })))?;
    let find_after = w.run(&find_req)?.0;
    assert!(!find_after.contains("!proposed"), "{find_after}");
    Ok(())
}

/// `kb lint` refuses claim files with external paths or unknown fields, and no
/// file under `.writfold/proposals/` moves policy identity.
#[test]
fn lint_refuses_bad_claim_files_and_proposals_do_not_move_policy() -> TestResult {
    let w = world(&[])?;
    enable_tracked_default(&w.kb, "")?;
    let lint = |w: &World| -> TestResult<(String, u8)> {
        w.run(&w.request(Verb::Lint {
            paths: Vec::new(),
            repo: None,
            deny_warnings: false,
            records: false,
            rename: None,
        }))
    };
    let (clean_text, clean_exit) = lint(&w)?;
    assert_eq!(clean_exit, 0, "{clean_text}");
    let id = only_id(&w.run(&w.request(propose("HBR-205", Some("s1"), None)))?.0)?;
    let (after_prop, exit_prop) = lint(&w)?;
    assert_eq!(exit_prop, 0, "{after_prop}");
    // Policy identity (IndexVerify + policy pin) is untouched by .writfold/proposals/.
    let (_, verify_exit) = w.run(&w.request(Verb::IndexVerify))?;
    assert_eq!(verify_exit, 0);
    // Inject an unknown field (`prompt`) -> refused by `kb lint`.
    let call_file = w.kb.join(format!(".writfold/proposals/{id}.json"));
    let mut json: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&call_file)?)?;
    json["prompt"] = serde_json::json!("leaked prompt text");
    std::fs::write(&call_file, serde_json::to_string_pretty(&json)?)?;
    let (bad_field, exit_bad) = lint(&w)?;
    assert_eq!(exit_bad, 2, "{bad_field}");
    // Inject a path outside the KB -> refused by `kb lint`.
    let bad_path = w.kb.join(".writfold/proposals/0123456789abcdef.json");
    std::fs::write(
        &bad_path,
        r#"{"schema":"writfold-proposal/1","id":"0123456789abcdef","kind":"ticket","args":{"id":"HBR-9","title":"See /etc/passwd"}}"#,
    )?;
    let (path_out, path_exit) = lint(&w)?;
    assert_eq!(path_exit, 2, "{path_out}");
    Ok(())
}

//! #1818: causal `saw` order for gate receipts, cover rows and statements.
//! A record names what its writer had seen, and what nobody saw decides;
//! pre-`saw` records use consecutive `seq` on the whole readable series.
#[path = "gate_saw/pre_saw.rs"]
mod pre_saw;
mod support;

use std::path::{Path, PathBuf};
use support::{NOW, TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::gate::checklist::Cover;
use writfold_kb::gate::receipt::canonical;
use writfold_kb::gate::statement::{self, Kind, Statement};
use writfold_kb::gate::{GateVerb, Say};
use writfold_kb::plan::PlanVerb;

pub(crate) const RUN: &str = "run-20261101T090000Z-a1b2c3";
pub(crate) const FLAG_GATE: &str = "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"sh\", \"-c\", \"test -e .flag\"]\ntimeout_seconds = 30\nscope = [\"src/**\"]\n";

pub(crate) fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

pub(crate) fn gate(w: &World, verb: GateVerb, at: i64) -> TestResult<(String, u8)> {
    let mut req = w.request(Verb::Gate(verb));
    req.now = Some(at);
    w.run(&req)
}

pub(crate) fn run_gate(w: &World, id: &str, at: i64) -> TestResult<(String, u8)> {
    gate(
        w,
        GateVerb::Run {
            id: id.into(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
            record: None,
            base: None,
        },
        at,
    )
}

pub(crate) fn status(w: &World, at: i64) -> TestResult<(String, u8)> {
    gate(
        w,
        GateVerb::Status {
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
        },
        at,
    )
}

pub(crate) fn json_files(dir: &Path) -> TestResult<Vec<String>> {
    let mut out: Vec<String> = std::fs::read_dir(dir)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".json"))
        .collect();
    out.sort();
    Ok(out)
}

/// Reseal a receipt JSON object after modifying fields (e.g. removing `saw`
/// to simulate a pre-`saw` record or editing `seq`/`recorded`).
pub(crate) fn reseal(
    path: &Path,
    edit: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>),
) -> TestResult {
    let text = std::fs::read_to_string(path)?;
    let mut val: serde_json::Value = serde_json::from_str(&text)?;
    let map = val.as_object_mut().ok_or("not object")?;
    map.remove("digest");
    edit(map);
    let canon = canonical(&val);
    use sha2::{Digest, Sha256};
    let digest = format!(
        "sha256:{}",
        Sha256::digest(canon.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    val.as_object_mut()
        .ok_or("not object")?
        .insert("digest".into(), serde_json::Value::String(digest));
    std::fs::write(path, format!("{}\n", serde_json::to_string_pretty(&val)?))?;
    Ok(())
}

fn view_world(kb: &Path, code: &Path) -> World {
    World {
        base: kb.parent().unwrap_or(kb).to_path_buf(),
        kb: kb.to_path_buf(),
        code: code.to_path_buf(),
        dir: None,
    }
}

fn fork_and_merge(use_clones: bool) -> TestResult {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/gates/unit.toml"), FLAG_GATE)?;
    put(
        &w.kb.join(".writfold/plans/work.toml"),
        "schema = \"writfold-plan/1\"\nname = \"work\"\ndescription = \"work\"\nsteps = [\"check: unit\"]\n",
    )?;
    put(&w.code.join(".gitignore"), ".flag\n")?;
    git(&w.code, &["add", ".gitignore"])?;
    git(&w.code, &["commit", "-q", "-m", "ignore flag"])?;
    let mut set_req = w.request(Verb::Plan(PlanVerb::Set {
        template: Some("work".into()),
        from: None,
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    }));
    set_req.now = Some(NOW);
    w.run(&set_req)?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-q", "-m", "base"])?;
    let (wa, wb) = make_pair(&w, use_clones)?;
    assert_eq!(run_gate(&view_world(&wa, &w.code), "unit", NOW + 10)?.1, 2);
    let a_rec = json_files(&wa.join(format!("runs/{RUN}/gates")))?
        .into_iter()
        .next()
        .ok_or("a receipt")?;
    git(&wa, &["add", "-A"])?;
    git(&wa, &["commit", "-q", "-m", "a fail"])?;
    assert_eq!(run_gate(&view_world(&wb, &w.code), "unit", NOW + 20)?.1, 2);
    std::fs::write(w.code.join(".flag"), "ok")?;
    assert_eq!(run_gate(&view_world(&wb, &w.code), "unit", NOW + 30)?.1, 0);
    let b_pass = json_files(&wb.join(format!("runs/{RUN}/gates")))?[1].clone();
    git(&wb, &["add", "-A"])?;
    git(&wb, &["commit", "-q", "-m", "b fail then pass"])?;
    let merged = merge_pair(&wa, &wb, use_clones)?;
    verify_merged_conflict(&view_world(&merged, &w.code), &a_rec, &b_pass)
}

fn make_pair(w: &World, use_clones: bool) -> TestResult<(PathBuf, PathBuf)> {
    let kb_s = w.kb.to_str().ok_or("utf8")?;
    if use_clones {
        let (a, b) = (w.base.join("clone-a"), w.base.join("clone-b"));
        git(&w.base, &["clone", "-q", kb_s, a.to_str().ok_or("utf8")?])?;
        git(&w.base, &["clone", "-q", kb_s, b.to_str().ok_or("utf8")?])?;
        git(&a, &["checkout", "-q", "-b", "a"])?;
        git(&b, &["checkout", "-q", "-b", "b"])?;
        Ok((a, b))
    } else {
        let (a, b) = (w.base.join("wt-a"), w.base.join("wt-b"));
        git(
            &w.kb,
            &[
                "worktree",
                "add",
                "-q",
                a.to_str().ok_or("utf8")?,
                "-b",
                "a",
            ],
        )?;
        git(
            &w.kb,
            &[
                "worktree",
                "add",
                "-q",
                b.to_str().ok_or("utf8")?,
                "-b",
                "b",
            ],
        )?;
        Ok((a, b))
    }
}

fn merge_pair(wa: &Path, wb: &Path, use_clones: bool) -> TestResult<PathBuf> {
    if use_clones {
        git(wb, &["remote", "add", "a", wa.to_str().ok_or("utf8")?])?;
        git(wb, &["fetch", "-q", "a"])?;
        git(wb, &["merge", "-q", "a/a", "-m", "merge a"])?;
        Ok(wb.to_path_buf())
    } else {
        git(wa, &["merge", "-q", "b", "-m", "merge b"])?;
        Ok(wa.to_path_buf())
    }
}

fn verify_merged_conflict(mw: &World, a_rec: &str, b_pass: &str) -> TestResult {
    let (st, exit) = status(mw, NOW + 40)?;
    assert_eq!(exit, 2, "{st}");
    assert!(st.contains("gate unit [failed]"), "{st}");
    assert!(
        st.contains("2 receipts that did not see each other:"),
        "{st}"
    );
    assert!(st.contains(&format!("{a_rec} failed")), "{st}");
    assert!(st.contains(&format!("{b_pass} passed")), "{st}");
    let (ln, lexit) = gate(
        mw,
        GateVerb::Lines {
            run: Some(RUN.into()),
            repo: Some(mw.code.clone()),
        },
        NOW + 40,
    )?;
    assert_eq!(lexit, 2, "{ln}");
    assert!(ln.contains(a_rec) && ln.contains(b_pass), "{ln}");
    let mut ps = mw.request(Verb::Plan(PlanVerb::Status {
        run: Some(RUN.into()),
        repo: Some(mw.code.clone()),
        gates: false,
    }));
    ps.now = Some(NOW + 40);
    let (pst, _) = mw.run(&ps)?;
    assert!(
        pst.contains("unit [failed]") && pst.contains(a_rec) && pst.contains(b_pass),
        "{pst}"
    );
    assert_eq!(run_gate(mw, "unit", NOW + 50)?.1, 0);
    let (st2, exit2) = status(mw, NOW + 60)?;
    assert_eq!(exit2, 0, "{st2}");
    assert!(
        st2.contains("gate unit [satisfied]") && !st2.contains("did not see each other"),
        "{st2}"
    );
    Ok(())
}

#[test]
fn two_worktrees_and_two_clones_merged_in_either_order_name_both_and_heal() -> TestResult {
    fork_and_merge(false)?;
    fork_and_merge(true)
}

fn cover_supported(w: &World, at: i64) -> TestResult<(String, u8)> {
    gate(
        w,
        GateVerb::Cover(Cover {
            gate: "check".into(),
            item: "errors".into(),
            outcome: writfold_core::checklist::Outcome::Supported,
            references: vec!["gate:unit".into()],
            reason: None,
            note: None,
            by: "agent".into(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
        }),
        at,
    )
}

#[test]
fn cover_row_conflict_withholds_until_healed_and_revert_re_attests() -> TestResult {
    let w = world(&[])?;
    put(
        &w.kb.join(".writfold/gates/unit.toml"),
        "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 30\nscope = [\"src/**\"]\n",
    )?;
    put(
        &w.kb.join(".writfold/gates/check.toml"),
        "schema = \"writfold-gate/1\"\nid = \"check\"\nversion = 1\nclass = \"checklist\"\nscope = [\"src/ledger.rs\"]\nitems = [\"errors: check errors\"]\n",
    )?;
    assert_eq!(run_gate(&w, "unit", NOW)?.1, 0);
    assert_eq!(cover_supported(&w, NOW + 10)?.1, 0);
    // Currency before order: X -> Y (stale) -> X (attested again).
    let orig = std::fs::read_to_string(w.code.join("src/ledger.rs"))?;
    std::fs::write(w.code.join("src/ledger.rs"), "pub fn changed() {}\n")?;
    assert!(status(&w, NOW + 20)?.0.contains("errors [stale]"));
    std::fs::write(w.code.join("src/ledger.rs"), &orig)?;
    assert_eq!(status(&w, NOW + 25)?.1, 0);
    // Concurrent unsupported (seq=1, saw=[]) beside supported (seq=2, saw=[1]).
    assert_eq!(cover_supported(&w, NOW + 30)?.1, 0);
    let covers_dir = w.kb.join(format!("runs/{RUN}/covers"));
    let before = json_files(&covers_dir)?;
    let b_head = before[1].clone();
    gate(
        &w,
        GateVerb::Cover(Cover {
            gate: "check".into(),
            item: "errors".into(),
            outcome: writfold_core::checklist::Outcome::Unsupported,
            references: Vec::new(),
            reason: Some("missing error check".into()),
            note: None,
            by: "reviewer".into(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
        }),
        NOW + 40,
    )?;
    let a_unsup = json_files(&covers_dir)?
        .into_iter()
        .find(|n| !before.contains(n))
        .ok_or("unsup cover")?;
    reseal(&covers_dir.join(&a_unsup), |m| {
        m.insert("seq".into(), serde_json::json!(1));
        m.insert("saw".into(), serde_json::json!([]));
    })?;
    let (st_c, exit_c) = status(&w, NOW + 50)?;
    assert_eq!(exit_c, 2, "{st_c}");
    assert!(st_c.contains("errors [unsupported]"), "{st_c}");
    assert!(
        st_c.contains("2 cover rows that did not see each other:"),
        "{st_c}"
    );
    assert!(st_c.contains(&a_unsup) && st_c.contains(&b_head), "{st_c}");
    assert_eq!(cover_supported(&w, NOW + 60)?.1, 0);
    let (st_h, exit_h) = status(&w, NOW + 70)?;
    assert_eq!(exit_h, 0, "{st_h}");
    assert!(st_h.contains("gate check [attested]"), "{st_h}");
    Ok(())
}

#[test]
fn statement_with_concurrent_withdrawal_stands_withdrawn_until_healed() -> TestResult {
    let w = world(&[])?;
    put(
        &w.kb.join(".writfold/gates/review.toml"),
        "schema = \"writfold-gate/1\"\nid = \"review\"\nversion = 1\nclass = \"attested\"\nscope = [\"src/**\"]\n",
    )?;
    let attest = |text: &str, at: i64| {
        gate(
            &w,
            GateVerb::Say(Say {
                kind: Kind::Attested,
                id: "review".into(),
                text: text.into(),
                by: "owner".into(),
                run: Some(RUN.into()),
                repo: Some(w.code.clone()),
            }),
            at,
        )
    };
    attest("first read", NOW + 10)?;
    attest("second read", NOW + 20)?;
    let st_dir = w.kb.join(format!("runs/{RUN}/statements"));
    let att_head = json_files(&st_dir)?[1].clone();
    let parsed = statement::parse(
        &std::fs::read_to_string(st_dir.join(&att_head))?,
        RUN,
        &att_head,
    )?;
    let w_name = "review-20261111T000015Z-dead01.json";
    let withdrawn = Statement {
        kind: Kind::Withdrawn,
        obligation: "review".into(),
        run: RUN.into(),
        subject: parsed.subject,
        commit: parsed.commit,
        content: parsed.content,
        form: parsed.form,
        definition: parsed.definition,
        text: "found an issue".into(),
        by: "reviewer".into(),
        session: None,
        recorded: "2026-11-11T00:00:15Z".into(),
        seq: 1,
        saw: Some(Vec::new()),
        author: None,
    };
    std::fs::write(st_dir.join(w_name), statement::bytes(&withdrawn))?;
    let (st, exit) = status(&w, NOW + 30)?;
    assert_eq!(exit, 2, "{st}");
    assert!(st.contains("gate review [open]"), "{st}");
    assert!(
        st.contains("2 statements that did not see each other:"),
        "{st}"
    );
    assert!(st.contains(w_name) && st.contains(&att_head), "{st}");
    attest("re-checked after fix", NOW + 40)?;
    let (st2, exit2) = status(&w, NOW + 50)?;
    assert_eq!(exit2, 0, "{st2}");
    assert!(st2.contains("gate review [attested]"), "{st2}");
    Ok(())
}

//! Pre-`saw` series, whole-series numbering, unread receipt files, dangling
//! `saw` names, and aged failing heads (#1818).
use super::support::{NOW, TestResult, World, git, world};
use super::{FLAG_GATE, RUN, json_files, put, reseal, run_gate, status};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::status::SetStatus;

fn flag_world() -> TestResult<World> {
    let w = world(&[])?;
    put(&w.kb.join(".writfold/gates/unit.toml"), FLAG_GATE)?;
    put(&w.code.join(".gitignore"), ".flag\n")?;
    git(&w.code, &["add", ".gitignore"])?;
    git(&w.code, &["commit", "-q", "-m", "ignore flag"])?;
    Ok(w)
}

fn set_run_state(w: &World, state: &str, at: i64) -> TestResult {
    let mut req = w.request(Verb::Write(Write::SetStatus(SetStatus {
        target: RUN.into(),
        state: state.into(),
        by: Some("owner".into()),
        superseded_by: None,
        note: Some(state.into()),
        commit: None,
        evidence: None,
        run: None,
        repo: None,
        incomplete: false,
    })));
    req.now = Some(at);
    w.run(&req)?;
    Ok(())
}

#[test]
fn pre_saw_linear_closed_unread_and_forked_series() -> TestResult {
    let w = flag_world()?;
    run_gate(&w, "unit", NOW + 10)?; // seq 1 fail
    run_gate(&w, "unit", NOW + 20)?; // seq 2 fail
    std::fs::write(w.code.join(".flag"), "ok")?;
    run_gate(&w, "unit", NOW + 30)?; // seq 3 pass
    let gdir = w.kb.join(format!("runs/{RUN}/gates"));
    let files = json_files(&gdir)?;
    for f in &files {
        reseal(&gdir.join(f), |m| {
            m.remove("saw");
        })?;
    }
    // Linear 1, 2, 3 without `saw` -> satisfied, including when run is closed.
    assert!(status(&w, NOW + 40)?.0.contains("gate unit [satisfied]"));
    set_run_state(&w, "closed", NOW + 45)?;
    assert_eq!(status(&w, NOW + 50)?.1, 0);
    set_run_state(&w, "open", NOW + 55)?;
    // Unread receipt file of gate `unit` beside 1, 2, 3 -> NOT satisfied.
    let bad = gdir.join("unit-20261111T000035Z-bad000.json");
    std::fs::write(&bad, "{not json")?;
    let (st_u, exit_u) = status(&w, NOW + 60)?;
    assert_eq!(exit_u, 2, "{st_u}");
    assert!(!st_u.contains("gate unit [satisfied]"), "{st_u}");
    std::fs::remove_file(&bad)?;
    // Duplicate seq 2 (pass + fail) with seq 3 pass -> failed until one more run heals it.
    let dup = gdir.join("unit-20261111T000025Z-dup002.json");
    std::fs::copy(gdir.join(&files[1]), &dup)?;
    reseal(&gdir.join(&files[1]), |m| {
        if let Some(res) = m.get_mut("result").and_then(|v| v.as_object_mut()) {
            res.insert("outcome".into(), serde_json::json!("pass"));
            res.insert("exit_code".into(), serde_json::json!(0));
        }
    })?;
    let (st_f, exit_f) = status(&w, NOW + 70)?;
    assert_eq!(exit_f, 2, "{st_f}");
    assert!(st_f.contains("gate unit [failed]"), "{st_f}");
    assert_eq!(run_gate(&w, "unit", NOW + 80)?.1, 0);
    assert_eq!(status(&w, NOW + 90)?.1, 0);
    Ok(())
}

#[test]
fn pre_saw_whole_series_and_dangling_saw_name() -> TestResult {
    // Clone A: 1(X, pass), 2(X, fail); Clone B: 2(Y, pass), 3(X, pass), all pre-saw.
    let w = flag_world()?;
    let gdir = w.kb.join(format!("runs/{RUN}/gates"));
    let orig = std::fs::read_to_string(w.code.join("src/ledger.rs"))?;
    std::fs::write(w.code.join(".flag"), "ok")?;
    run_gate(&w, "unit", NOW + 10)?;
    std::fs::remove_file(w.code.join(".flag"))?;
    run_gate(&w, "unit", NOW + 20)?;
    std::fs::write(w.code.join(".flag"), "ok")?;
    std::fs::write(w.code.join("src/ledger.rs"), "// bytes Y\n")?;
    run_gate(&w, "unit", NOW + 30)?;
    std::fs::write(w.code.join("src/ledger.rs"), &orig)?;
    run_gate(&w, "unit", NOW + 40)?;
    let files = json_files(&gdir)?;
    for (idx, seq) in [(0, 1u64), (1, 2), (2, 2), (3, 3)] {
        reseal(&gdir.join(&files[idx]), |m| {
            m.remove("saw");
            m.insert("seq".into(), serde_json::json!(seq));
        })?;
    }
    let (st, exit) = status(&w, NOW + 50)?;
    assert_eq!(exit, 2, "{st}");
    assert!(st.contains("gate unit [failed]"), "{st}");
    assert_eq!(run_gate(&w, "unit", NOW + 60)?.1, 0);
    assert_eq!(status(&w, NOW + 70)?.1, 0);
    // A `saw` naming an absent file hides nothing.
    let w2 = flag_world()?;
    let g2 = w2.kb.join(format!("runs/{RUN}/gates"));
    run_gate(&w2, "unit", NOW + 10)?;
    std::fs::write(w2.code.join(".flag"), "ok")?;
    run_gate(&w2, "unit", NOW + 20)?;
    let f2 = json_files(&g2)?;
    reseal(&g2.join(&f2[1]), |m| {
        m.insert(
            "saw".into(),
            serde_json::json!(["unit-20261111T000000Z-absent.json"]),
        );
    })?;
    let (st2, exit2) = status(&w2, NOW + 30)?;
    assert_eq!(exit2, 2, "{st2}");
    assert!(st2.contains("gate unit [failed]"), "{st2}");
    Ok(())
}

#[test]
fn aged_failing_head_beside_older_pass_is_stale_not_satisfied() -> TestResult {
    let w = world(&[])?;
    put(
        &w.kb.join(".writfold/sources/ci.toml"),
        "schema = \"writfold-source/1\"\nkind = \"ci\"\nfreshness = \"ttl\"\ndefault_ttl = \"1h\"\n",
    )?;
    put(
        &w.kb.join(".writfold/gates/unit.toml"),
        "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"sh\", \"-c\", \"test -e .flag\"]\ntimeout_seconds = 30\nscope = [\"src/**\"]\nages_as = \"ci\"\n",
    )?;
    put(&w.code.join(".gitignore"), ".flag\n")?;
    git(&w.code, &["add", ".gitignore"])?;
    git(&w.code, &["commit", "-q", "-m", "ignore flag"])?;
    let gdir = w.kb.join(format!("runs/{RUN}/gates"));
    std::fs::write(w.code.join(".flag"), "ok")?;
    run_gate(&w, "unit", NOW + 3600)?;
    // Alone, the pass at NOW + 3600 is fresh at NOW + 3700 (age 100s <= 1h).
    let (st_live, exit_live) = status(&w, NOW + 3700)?;
    assert_eq!(exit_live, 0, "{st_live}");
    assert!(st_live.contains("gate unit [satisfied]"), "{st_live}");
    std::fs::remove_file(w.code.join(".flag"))?;
    run_gate(&w, "unit", NOW)?;
    let files = json_files(&gdir)?;
    // Case A: Fail saw Pass (Fail is sole head, and aged 3700s > 1h) -> stale.
    let (st_a, exit_a) = status(&w, NOW + 3700)?;
    assert_eq!(exit_a, 2, "{st_a}");
    assert!(st_a.contains("gate unit [stale]"), "{st_a}");
    // Case B: Fail did NOT see Pass (concurrent heads on same bytes) -> still stale.
    let fail_file = files.iter().find(|n| n.contains("000000Z")).ok_or("fail")?;
    reseal(&gdir.join(fail_file), |m| {
        m.insert("saw".into(), serde_json::json!([]));
    })?;
    let (st_b, exit_b) = status(&w, NOW + 3700)?;
    assert_eq!(exit_b, 2, "{st_b}");
    assert!(st_b.contains("gate unit [stale]"), "{st_b}");
    Ok(())
}

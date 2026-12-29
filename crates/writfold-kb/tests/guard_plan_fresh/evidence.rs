//! `plan.fresh` uses a step's own judgments, not the run-wide gate list.
use super::{
    FRESH, RUN, UNIT, advance, check, definition, delivery, edit, guarded, helpers, passed, plan,
    refusal, rule, set, set_and_advance,
};
use crate::support::{NOW, TestResult};
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::gate::statement::{self, Kind};
use writfold_kb::plan::PlanVerb;

#[test]
fn only_done_steps_in_live_rounds_count() -> TestResult {
    let w = guarded()?;
    definition(&w, "unit", &UNIT.replace("true", "false"))?;
    let body =
        "schema = \"writfold-plan/1\"\nname = \"attempt\"\nsteps = [\"try: premise=HBR-101\"]\n";
    helpers::put(&w.kb.join(".writfold/plans/attempt.toml"), body)?;
    set(
        &w,
        &["skip: unit", "loop: unit loop=attempt max=2", "later: unit"],
    )?;
    passed(&w)?;
    let skip = PlanVerb::Skip {
        reason: "not needed".into(),
        by: "owner".into(),
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    };
    assert_eq!(
        w.run(&w.operator_request(writfold_kb::Verb::Plan(skip)))?.1,
        0
    );
    advance(&w)?;
    edit(&w)?;
    assert!(refusal(&w, false)?.contains("attempt#1/try"));
    assert_eq!(check(&w, "unit")?, 2);
    let again = PlanVerb::Again {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    };
    assert_eq!(plan(&w, again)?, 0);
    // No live done member. The skipped step and open loop owe a failed gate.
    passed(&w)?;
    advance(&w)?;
    passed(&w)?;
    edit(&w)?;
    let why = refusal(&w, false)?;
    assert!(
        why.contains("attempt#2/try") && !why.contains("more stale"),
        "{why}"
    );
    Ok(())
}

#[test]
fn a_run_record_gate_keeps_its_closed_window() -> TestResult {
    let w = guarded()?;
    let backfill = "schema = \"writfold-gate/1\"\nid = \"backfill\"\nversion = 1\nclass = \"run-record\"\nrequire = [\"research.backfilled\"]\n";
    definition(&w, "backfill", backfill)?;
    set(&w, &["read: backfill", "later: backfill"])?;
    edit(&w)?;
    assert_eq!(check(&w, "backfill")?, 0);
    advance(&w)?;
    edit(&w)?;
    passed(&w)?;
    Ok(())
}

#[test]
fn an_accepted_waiver_is_disclosed_but_a_rejected_one_is_stale() -> TestResult {
    let w = guarded()?;
    definition(&w, "unit", UNIT)?;
    helpers::say(&w, Kind::Waived, "unit")?;
    set_and_advance(&w, &["check: unit"])?;
    passed(&w)?;
    let (status, _) = helpers::status(&w)?;
    let waiver = &helpers::row(&status, "commit")?["more"][0];
    assert!(
        waiver["text"]
            .to_string()
            .contains("looked at it, by owner"),
        "{status}"
    );
    let path = waiver["path"].as_str().ok_or("waiver path")?;
    let file = w.kb.join(path);
    let name = file.file_name().and_then(|n| n.to_str()).ok_or("name")?;
    let mut said = statement::parse(&std::fs::read_to_string(&file)?, RUN, name)?;
    // As in policy_gates, file a statement by hand for a narrowed policy.
    definition(&w, "unit", &format!("{UNIT}accept = [\"satisfied\"]\n"))?;
    said.definition = writfold_kb::gate::def::find_repository(&w.kb, Some(&w.code), "unit")?.digest;
    std::fs::write(&file, statement::bytes(&said))?;
    let why = refusal(&w, false)?;
    assert!(why.contains("unit [waived, not accepted]"), "{why}");
    Ok(())
}

#[test]
fn a_done_delivery_depends_on_its_bound_candidate_and_discloses_waivers() -> TestResult {
    let mode = "schema = \"writfold-delivery-mode/1\"\nmode = \"brief\"\nchecks = [\"paragraphs.bounded\"]\nparagraph_words = 5\n";
    let w = delivery::kb(&[("brief.toml", mode)])?;
    rule(&w.kb, "commit", FRESH)?;
    set(&w, &["publish: deliver:brief"])?;
    let id = delivery::prepare(&w, "brief", delivery::CLEAN, NOW + 60)?;
    let say = DeliverVerb::Say {
        kind: Kind::Waived,
        candidate: Some(id.clone()),
        check: "paragraphs.bounded".into(),
        text: "length reviewed".into(),
        by: "owner".into(),
        run: Some(RUN.into()),
        mode: None,
    };
    let mut req = w.operator_request(writfold_kb::Verb::Deliver(say));
    req.now = Some(NOW + 120);
    assert_eq!(w.run(&req)?.1, 0);
    advance(&w)?;
    delivery::prepare(&w, "brief", "other draft\n", NOW + 180)?;
    passed(&w)?;
    let (status, _) = helpers::status(&w)?;
    let waiver = &helpers::row(&status, "commit")?["more"][0];
    assert!(
        waiver["text"]
            .to_string()
            .contains("length reviewed, by owner"),
        "{status}"
    );
    std::fs::write(
        delivery::payload_path(&w, &id, "candidate.md"),
        "another payload\n",
    )?;
    let why = refusal(&w, false)?;
    assert!(
        why.contains("deliver:brief [") && why.contains(&id),
        "{why}"
    );
    Ok(())
}

#[test]
fn a_failed_git_hash_is_a_doubt_even_beside_a_stale_gate() -> TestResult {
    let w = guarded()?;
    definition(&w, "unit", UNIT)?;
    set(
        &w,
        &[
            "check: unit premise=HBR-101 premise=HBR-99",
            "again: premise=HBR-101",
        ],
    )?;
    assert_eq!(check(&w, "unit")?, 0);
    advance(&w)?;
    advance(&w)?;
    passed(&w)?;
    // A line break in the path cannot be sent to Git's --stdin-paths.
    // The index still holds the ID and its file still exists.
    std::fs::rename(
        w.kb.join(super::RECORD),
        w.kb.join("ktlo/2026/hbr-101-\nunhashable.md"),
    )?;
    let doubt = refusal(&w, true)?;
    assert!(
        doubt.contains("cannot read premise HBR-101 of step relies#1/check"),
        "{doubt}"
    );
    assert!(doubt.contains("and 1 more unread step"), "{doubt}");
    helpers::put(&w.code.join("src/ledger.rs"), "pub fn moved() {}\n")?;
    let mixed = refusal(&w, false)?;
    assert!(
        mixed.contains("unit [stale]; next: writfold kb gate run unit"),
        "{mixed}"
    );
    assert!(mixed.contains(&doubt), "{mixed}");
    // The unhashable path must not hide a change in the same batch.
    assert_eq!(check(&w, "unit")?, 0);
    let other = w.kb.join("ktlo/2026/hbr-99-flush-stall.md");
    std::fs::write(
        &other,
        format!("{}\nEdited.\n", std::fs::read_to_string(&other)?),
    )?;
    let mixed = refusal(&w, false)?;
    assert!(mixed.contains("premise HBR-99 [moved]"), "{mixed}");
    assert!(mixed.contains(&doubt), "{mixed}");
    Ok(())
}

#[test]
fn a_lapsed_attestation_does_not_offer_the_persons_command() -> TestResult {
    let w = guarded()?;
    definition(&w, "review", helpers::REVIEW)?;
    helpers::say(&w, Kind::Attested, "review")?;
    set_and_advance(&w, &["read: review"])?;
    helpers::put(&w.code.join("src/ledger.rs"), "pub fn moved() {}\n")?;
    let why = refusal(&w, false)?;
    assert!(
        why.contains("review [") && why.contains("next: writfold kb plan status"),
        "{why}"
    );
    assert!(!why.contains("gate attest"), "{why}");
    Ok(())
}

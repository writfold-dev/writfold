//! What a gate run is about (#1215): the subjects as `gate status`,
//! `gate lines`, plans, waivers and withdrawals read them.
mod gate_about_support;
mod support;

use gate_about_support::{
    RUN, brief, call, define, done_event, flags, has, lines, review, rows, run, said, say, status,
};
use support::{TestResult, world};
use writfold_kb::Verb;
use writfold_kb::gate::statement::Kind;
use writfold_kb::plan::PlanVerb;

#[test]
fn a_reader_that_names_nothing_needs_every_subject_and_says_which_is_not() -> TestResult {
    let w = world(&[])?;
    review(&w, "")?;
    let file = brief(&w, "brief.md", "ok\n")?;
    let (text, exit) = status(&w, &[], 10)?;
    has(&text, "gate review [open]")?;
    has(
        &text,
        "next: writfold kb gate run review --about pr=VALUE --about brief=FILE",
    )?;
    assert_eq!(exit, 2, "{text}");
    let (text, exit) = run(&w, "org/repo#12-bad", &file, 60)?;
    assert_eq!(exit, 2, "{text}");
    let (text, exit) = run(&w, "org/repo#13", &file, 120)?;
    // The run answers for the subject it ran.
    assert_eq!(rows(&text).len(), 1, "{text}");
    has(&text, "about pr=org/repo#13 brief=sha256:")?;
    assert_eq!(exit, 0, "{text}");

    let (text, _) = status(&w, &[], 180)?;
    let found = rows(&text);
    assert_eq!(found.len(), 2, "{text}");
    assert!(
        found[0].contains("[satisfied]") && found[0].contains("#13"),
        "{text}"
    );
    assert!(
        found[1].contains("[failed]") && found[1].contains("#12-bad"),
        "{text}"
    );
    has(
        &text,
        "next: writfold kb gate run review --about pr=org/repo#12-bad --about brief=FILE",
    )?;
    has(
        &text,
        "or, when this run does not answer for it: writfold kb gate withdraw review --about pr=org/repo#12-bad --reason TEXT --by WHO",
    )?;

    let (text, exit) = lines(&w, &[], 200)?;
    assert_eq!(exit, 2, "{text}");
    has(&text, "0 of 1 satisfied")?;
    has(&text, "about pr=org/repo#12-bad")?;

    let (text, exit) = lines(&w, &["pr=org/repo#13"], 210)?;
    assert_eq!(exit, 0, "{text}");
    assert!(!text.contains("#12-bad"), "{text}");
    let (text, _) = status(&w, &["pr=org/repo#99"], 220)?;
    has(&text, "gate review [open]")?;
    has(&text, "about pr=org/repo#99")?;
    has(
        &said(status(&w, &["issue=1"], 230)),
        "no gate declares about issue",
    )?;
    Ok(())
}

#[test]
fn one_subject_judged_twice_is_decided_by_the_newer_and_says_the_file_moved() -> TestResult {
    let w = world(&[])?;
    review(&w, "")?;
    let bad = brief(&w, "one.md", "bad\n")?;
    let good = brief(&w, "two.md", "better\n")?;
    run(&w, "7", &bad, 60)?;
    let (text, exit) = run(&w, "7", &good, 120)?;
    assert_eq!(exit, 0, "{text}");
    has(
        &text,
        "brief is not the file last judged about pr=7 (was sha256:",
    )?;
    let (text, _) = status(&w, &[], 180)?;
    assert_eq!(rows(&text).len(), 1, "{text}");
    has(&text, "gate review [satisfied]")?;
    has(&text, "earlier: brief=sha256:")?;
    let (text, _) = status(&w, &["pr=7", "brief=one.md"], 200)?;
    has(&text, "gate review [stale]")?;
    has(&text, "why: the brief given is not the one judged")?;
    let (text, _) = status(&w, &["pr=7", "brief=two.md"], 210)?;
    has(&text, "gate review [satisfied]")?;
    Ok(())
}

#[test]
fn a_withdrawn_subject_is_not_asked_about_until_a_receipt_it_did_not_see() -> TestResult {
    let w = world(&[])?;
    review(&w, "accept = [\"satisfied\"]\n")?;
    let file = brief(&w, "brief.md", "ok\n")?;
    has(
        &said(say(&w, Kind::Withdrawn, &["pr=21-bad"], 10)),
        "nothing to withdraw",
    )?;
    run(&w, "21-bad", &file, 60)?;
    has(
        &said(say(&w, Kind::Withdrawn, &[], 70)),
        "gate withdraw review names what it is about: --about pr=VALUE",
    )?;
    // Its `accept` takes no waiver, so a withdrawal is the way out.
    has(&said(say(&w, Kind::Waived, &["pr=21-bad"], 80)), "refused:")?;
    let (text, _) = say(&w, Kind::Withdrawn, &["pr=21-bad"], 90)?;
    has(&text, "!withdrawn")?;
    has(&text, "withdrawn: mistyped; meant 12 (by owner,")?;
    // Every subject withdrawn is owed, and says so.
    let (text, _) = status(&w, &[], 100)?;
    has(&text, "every subject is withdrawn")?;
    let (text, exit) = lines(&w, &[], 110)?;
    assert_eq!(exit, 2, "{text}");

    run(&w, "12", &file, 120)?;
    let (text, exit) = lines(&w, &[], 130)?;
    assert_eq!(exit, 0, "{text}");
    has(&text, "withdrawn")?;
    // Named, it keeps its standing.
    let (text, exit) = lines(&w, &["pr=21-bad"], 135)?;
    assert_eq!(exit, 2, "{text}");
    // A change in scope does not spend a withdrawal.
    std::fs::write(w.code.join("src/ledger.rs"), "// moved\n")?;
    let (text, _) = status(&w, &[], 140)?;
    has(&text, "!withdrawn")?;
    // A later receipt about it does.
    run(&w, "21-bad", &file, 150)?;
    let (text, _) = status(&w, &[], 160)?;
    assert!(!text.contains("!withdrawn"), "{text}");
    has(&text, "spent")?;
    Ok(())
}

#[test]
fn a_waiver_is_about_one_subject() -> TestResult {
    let w = world(&[])?;
    review(&w, "")?;
    let file = brief(&w, "brief.md", "ok\n")?;
    run(&w, "1-bad", &file, 60)?;
    run(&w, "2-bad", &file, 70)?;
    has(
        &said(say(&w, Kind::Waived, &[], 75)),
        "a waiver of review names what it is about: --about pr=VALUE",
    )?;
    has(
        &said(say(&w, Kind::Waived, &["brief=brief.md"], 76)),
        "never a file",
    )?;
    let (text, _) = say(&w, Kind::Waived, &["pr=1-bad"], 80)?;
    has(&text, "gate review [waived]")?;
    let (text, exit) = lines(&w, &[], 90)?;
    assert_eq!(exit, 2, "{text}");
    has(&text, "failed")?;
    say(&w, Kind::Waived, &["pr=2-bad"], 100)?;
    let (text, exit) = lines(&w, &[], 110)?;
    assert_eq!(exit, 0, "{text}");
    Ok(())
}

#[test]
fn a_plan_step_names_the_subject_that_is_owed_and_records_a_named_advance() -> TestResult {
    let w = world(&[])?;
    review(&w, "")?;
    let plans = w.kb.join(".writfold/plans");
    std::fs::create_dir_all(&plans)?;
    std::fs::write(
        plans.join("check.toml"),
        "schema = \"writfold-plan/1\"\nname = \"check\"\nsteps = [\"review: review\"]\n",
    )?;
    let plan = |verb: PlanVerb, at: i64| call(&w, Verb::Plan(verb), at);
    let (run_id, repo) = (Some(RUN.to_owned()), Some(w.code.clone()));
    plan(
        PlanVerb::Set {
            template: Some("check".into()),
            from: None,
            run: run_id.clone(),
            repo: repo.clone(),
        },
        10,
    )?;
    let advance = |about: &[&str], at: i64| {
        plan(
            PlanVerb::Advance {
                run: run_id.clone(),
                repo: repo.clone(),
                about: flags(about),
            },
            at,
        )
    };
    let file = brief(&w, "brief.md", "ok\n")?;
    run(&w, "12-bad", &file, 60)?;
    run(&w, "13", &file, 70)?;
    let (text, exit) = advance(&[], 80)?;
    assert_eq!(exit, 3, "{text}");
    has(&text, "owes: review about pr=12-bad [failed]")?;
    has(
        &text,
        "next: writfold kb gate run review --about pr=12-bad --about brief=FILE",
    )?;
    has(
        &text,
        "or, when this run does not answer for it: writfold kb gate withdraw review",
    )?;
    has(
        &said(advance(&["issue=1"], 90)),
        "no gate of this step declares about issue",
    )?;
    let (text, _) = advance(&["pr=13"], 100)?;
    has(&text, "recorded runs/")?;
    // Readers that name nothing still owe the subject that was left.
    has(
        &text,
        "no longer holds: review about pr=12-bad [failed]; the step was advanced with review about pr=13 named, and a reader that names nothing asks about every subject",
    )?;
    has(
        &text,
        "next: writfold kb gate run review --about pr=12-bad --about brief=FILE",
    )?;
    has(&text, "writfold kb gate withdraw review --about pr=12-bad")?;
    let done = done_event(&w)?;
    assert_eq!(done["gates"][0]["about"]["pr"]["text"], "13", "{done}");
    assert_eq!(
        done["gates"][0]["not_met"][0]["about"]["pr"]["text"],
        "12-bad"
    );
    assert_eq!(done["gates"][0]["not_met"][0]["standing"], "failed");
    let (text, _) = plan(
        PlanVerb::Status {
            run: run_id.clone(),
            repo: repo.clone(),
            gates: true,
        },
        110,
    )?;
    has(
        &text,
        "review was about pr=13; not met then: pr=12-bad [failed]",
    )?;
    Ok(())
}

/// A reader that names part of a subject is refused: what it gave would be
/// taken and then not used. A gate that declares none of the names is
/// judged as for a reader that names nothing.
#[test]
fn a_reader_that_names_part_of_a_subject_is_told_what_is_missing() -> TestResult {
    let w = world(&[])?;
    define(
        &w,
        "review",
        "about = [\"pr\", \"lang\"]\nabout_files = [\"brief\"]\n",
        &["true", "{about.pr}", "{about.lang}", "{about.brief}"],
    )?;
    define(
        &w,
        "issues",
        "about = [\"issue\"]\n",
        &["true", "{about.issue}"],
    )?;
    let file = brief(&w, "brief.md", "ok\n")?;
    let missing = "gate review is about pr and lang: name lang too";
    has(&said(status(&w, &["pr=1"], 10)), missing)?;
    has(&said(lines(&w, &["pr=1"], 20)), missing)?;
    has(
        &said(status(&w, &[&format!("brief={file}")], 30)),
        "name pr and lang too",
    )?;
    // Another gate's name alone leaves this one with every subject.
    let (text, exit) = status(&w, &["issue=3"], 35)?;
    assert_eq!(exit, 2, "{text}");
    has(&text, "gate review [open]")?;
    has(&text, "about issue=3")?;
    let plans = w.kb.join(".writfold/plans");
    std::fs::create_dir_all(&plans)?;
    std::fs::write(
        plans.join("check.toml"),
        "schema = \"writfold-plan/1\"\nname = \"check\"\nsteps = [\"review: review\"]\n",
    )?;
    let set = PlanVerb::Set {
        template: Some("check".into()),
        from: None,
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
    };
    call(&w, Verb::Plan(set), 40)?;
    let advance = PlanVerb::Advance {
        run: Some(RUN.into()),
        repo: Some(w.code.clone()),
        about: flags(&["pr=1"]),
    };
    has(&said(call(&w, Verb::Plan(advance), 50)), missing)?;
    Ok(())
}

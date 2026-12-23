//! The stop site and checkpoint drafts (#467).
use super::*;
use writfold_harness::turn::Ended;

const ASK_FIRST: &str = "schema = \"writfold-guard-rule/1\"\nid = \"ask-first\"\nevent = \"stop\"\nrequire = [\"saw:shell:writfold kb find\"]\naction = \"block\"\nlimit = 1\n";

fn site(policy: &mut CorePolicy, site: Site, said: Option<&str>) -> Verdict {
    policy.consult(Asked {
        site,
        agent: AgentId::MAIN,
        call: None,
        outcome: None,
        said,
    })
}

fn draft(policy: &CorePolicy) -> TestResult<Value> {
    let git = (policy.ws.repo.as_ref()).ok_or("no repository")?;
    let path = writfold_kb::draft::path(&git.git_dir.join("writfold"), "s1")?;
    Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
}

#[test]
fn an_unmet_stop_rule_refuses_every_stop_whatever_its_own_limit() -> TestResult {
    let (_dir, at) = kb("stop-unmet")?;
    std::fs::write(at.join(".writfold/guards/ask-first.toml"), ASK_FIRST)?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    for _ in 0..4 {
        let stopped = site(&mut policy, Site::Stop, Some("Done."));
        assert_eq!(stopped.decision, Decision::Deny);
        assert!(
            stopped
                .reason
                .contains("the turn continues at most 2 times, then ends with this owed"),
            "{}",
            stopped.reason
        );
        assert_eq!(stopped.fix.as_deref(), Some("writfold kb find"));
    }
    assert_eq!(draft(&policy)?["last_message"], "Done.");
    Ok(())
}

#[test]
fn a_met_stop_passes_and_keeps_the_turn_s_text_in_the_draft() -> TestResult {
    let (_dir, at) = kb("stop-met")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let stopped = site(&mut policy, Site::Stop, Some("All checked."));
    assert_eq!(stopped.decision, Decision::Pass);
    let kept = draft(&policy)?;
    assert_eq!(kept["last_message"], "All checked.");
    assert_eq!(kept["schema"], writfold_kb::draft::SCHEMA);
    Ok(())
}

#[test]
fn a_context_cut_and_the_session_end_write_the_draft() -> TestResult {
    let (_dir, at) = kb("cut")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    assert_eq!(
        site(&mut policy, Site::PreCompact, None).decision,
        Decision::Pass
    );
    assert!(
        draft(&policy)?.get("place").is_some(),
        "{}",
        draft(&policy)?
    );
    assert_eq!(
        policy.end(Some(Ended::Interrupted)).decision,
        Decision::Pass
    );
    assert_eq!(draft(&policy)?["ended"], "interrupted");
    Ok(())
}

#[test]
fn a_draft_that_cannot_be_written_refuses_the_stop() -> TestResult {
    let (_dir, at) = kb("stop-unwritable")?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    let git = (policy.ws.repo.as_ref()).ok_or("no repository")?;
    let path = writfold_kb::draft::path(&git.git_dir.join("writfold"), "s1")?;
    std::fs::create_dir_all(path.join("blocked"))?;
    let stopped = site(&mut policy, Site::Stop, Some("Done."));
    assert_eq!(stopped.decision, Decision::Deny);
    assert!(
        stopped
            .reason
            .starts_with("the checkpoint draft was not written at stop"),
        "{}",
        stopped.reason
    );
    Ok(())
}

/// The same rule file, with `mode = "audit"`, judged at the harness's stop
/// site as under Claude Code's hook (#508): the turn ends as if the rule
/// were not there, and the guard log holds what it would have done.
#[test]
fn an_audit_stop_rule_never_refuses_the_stop_and_is_logged() -> TestResult {
    let (_dir, at) = kb("stop-audit")?;
    std::fs::write(
        at.join(".writfold/guards/ask-first.toml"),
        format!("{ASK_FIRST}mode = \"audit\"\naudit_until = \"2099-12-31\"\n"),
    )?;
    let mut policy = CorePolicy::open(&at, &at, "s1", None)?;
    for _ in 0..3 {
        let stopped = site(&mut policy, Site::Stop, Some("Done."));
        assert_eq!(stopped.decision, Decision::Pass, "{}", stopped.reason);
    }
    let git = (policy.ws.repo.as_ref()).ok_or("no repository")?;
    let log = std::fs::read_to_string(git.git_dir.join("writfold/guard-log.jsonl"))?;
    // The evaluations; a rule's first match in a session is its own entry
    // (#719), counted in guard_stop_block.
    let evaluated = log.lines().filter(|l| !l.contains("\"kind\":\"matched\""));
    assert_eq!(evaluated.count(), 3, "{log}");
    assert!(
        log.contains("\"decided\":\"block\"") && log.contains("\"effect\":\"pass\""),
        "{log}"
    );
    Ok(())
}

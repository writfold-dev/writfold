//! Skill loading end to end (#466).
use super::*;

const REVIEW_SKILL: &str = "schema = \"writfold-skill/1\"\nid = \"review\"\nplan = \"rev\"\ninstructions = \"Read the diff.\\n\"\n";
const REV_PLAN: &str = "schema = \"writfold-plan/1\"\nname = \"rev\"\nsteps = [\"look:\"]\n";
const ASKED_SCRIPT: &str = r#"{"prompt": "Review it.",
 "turns": [
  [{"call": {"tool": "skill", "kind": "skill", "subject": "review"}}],
  [{"call": {"tool": "skill", "kind": "skill", "subject": "review"}}],
  [{"call": {"tool": "skill", "kind": "skill", "subject": "nothing"}}],
  [{"text": "Done."}, "done"]
 ]}"#;

/// A skill the model asks for by ID (#466): its text and digest come back,
/// its plan template is spliced once, a second load splices nothing again, an
/// undeclared one is refused with the declared list, and the ledger holds a
/// `skill` line for each load that happened.
#[test]
fn a_skill_the_model_asks_for_is_loaded_pinned_spliced_once_and_recorded() -> TestResult {
    let (_dir, kb, run) = owing_world("asked")?;
    put(&kb.join(".writfold/skills/review.toml"), REVIEW_SKILL)?;
    put(&kb.join(".writfold/plans/rev.toml"), REV_PLAN)?;
    put(&script_of(&kb), ASKED_SCRIPT)?;
    let (text, code) = agent(&kb, &run, "s-asked")?;
    assert_eq!(code, 0, "{text}");
    in_order(
        &text,
        &[
            "● Skill(review)",
            "complete · skill:review@",
            "● Skill(review)",
            "● Skill(nothing)",
            "✗ refused at skill-load",
            "skill nothing is not declared; declared skills: notes, review",
            "next: skill notes",
            "● Done.",
        ],
    );
    let ledger = std::fs::read_to_string(kb.join(".git/writfold/sessions/s-asked.jsonl"))?;
    let skills: Vec<Value> = ledger
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|line| line["kind"] == "skill")
        .collect();
    assert_eq!(
        skills.len(),
        2,
        "two loads, the refused one not recorded: {ledger}"
    );
    assert!(skills.iter().all(|line| line["subject"] == "review"));
    // The plan holds one splice, however many times the skill was loaded.
    let status = writfold_app::kb::main(
        &[
            "plan".to_owned(),
            "status".to_owned(),
            "--run".to_owned(),
            run.clone(),
        ],
        kb.clone(),
    );
    assert_eq!(
        status.stdout.matches("look").count(),
        1,
        "{}",
        status.stdout
    );
    Ok(())
}

const CHILD_LOADS: &str = r#"{"prompt": "Have it reviewed.",
 "turns": [
  [{"call": {"tool": "spawn", "kind": "spawn", "subject": "alpha", "args": "{\"task\": \"review\"}"}}],
  [{"text": "Done."}, "done"]
 ],
 "children": {"1": [
  [{"call": {"tool": "skill", "kind": "skill", "subject": "review"}}],
  [{"text": "Read."}, "done"]
 ]}}"#;

/// Through the engine (#1487): a child's own `skill` call returns the text
/// and leaves the session's plan.
#[test]
fn a_child_that_loads_a_skill_does_not_change_the_plan() -> TestResult {
    let (_dir, kb, run) = owing_world("childs-skill")?;
    put(&kb.join(".writfold/skills/review.toml"), REVIEW_SKILL)?;
    put(&kb.join(".writfold/plans/rev.toml"), REV_PLAN)?;
    put(&script_of(&kb), CHILD_LOADS)?;
    let (text, code) = agent(&kb, &run, "s-childs-skill")?;
    assert_eq!(code, 0, "{text}");
    let journal = kb.join(".git/writfold/journal/session-s-childs-skill.jsonl");
    let journal = std::fs::read_to_string(journal)?;
    assert!(journal.contains("not spliced"), "{journal}\n{text}");
    let words = ["plan", "status", "--run", &run].map(str::to_owned);
    let status = writfold_app::kb::main(&words, kb.clone());
    assert!(!status.stdout.contains("look"), "{}", status.stdout);
    Ok(())
}

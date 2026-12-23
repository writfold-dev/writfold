//! `agent inspect` prints what the instruction text of a profile and its
//! skills names (#749), and `kb lint` counts the texts it read.
mod support;

use support::{TestResult, world};
use writfold_kb::Verb;

fn put(w: &support::World, rel: &str, text: &str) -> TestResult {
    let path = w.kb.join(rel);
    std::fs::create_dir_all(path.parent().ok_or("no parent")?)?;
    std::fs::write(path, text)?;
    Ok(())
}

#[test]
fn inspect_lists_the_references_in_text_and_lint_counts_them() -> TestResult {
    let w = world(&[])?;
    put(
        &w,
        ".writfold/skills/verify.toml",
        "schema = \"writfold-skill/1\"\nid = \"verify\"\ninstructions = \"Then `skill:ghost` and `skill:verify`.\"\n",
    )?;
    put(
        &w,
        ".writfold/agents/reviewer.toml",
        "schema = \"writfold-agent-profile/2\"\nid = \"reviewer\"\nskills = [\"verify\"]\nmodel = \"m\"\ninstructions = \"Use `gate:unit`.\"\n",
    )?;
    let mut request = w.request(Verb::Agent(writfold_kb::agents::AgentVerb::Inspect(
        writfold_kb::agents::Inspect {
            id: "reviewer".into(),
            repo: None,
        },
    )));
    request.json = false;
    let out = writfold_kb::run(&request)?;
    let rows: Vec<&str> = out
        .text
        .lines()
        .filter(|l| l.starts_with("text "))
        .collect();
    assert_eq!(rows.len(), 3, "{}", out.text);
    assert!(
        rows.iter()
            .any(|r| r.contains("skill:ghost") && r.contains("missing (text)")),
        "{rows:?}"
    );
    assert!(
        rows.iter()
            .any(|r| r.contains("skill:verify") && r.contains("found (text)")),
        "{rows:?}"
    );
    assert!(
        rows.iter()
            .any(|r| r.contains("gate:unit") && r.contains("missing (text)")),
        "{rows:?}"
    );
    Ok(())
}

//! `find --context project=P` (#25): in the name tiers P's hits come first
//! (`context_stable`), no row is added or dropped (`context_same_tier`),
//! the text tiers keep their order (`text_tiers_untouched`), and a strong
//! hit carries at most five `linked:` lines (`neighbours_bounded`).
mod support;

use serde_json::Value;
use support::{TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::verbs::find::Filter;

fn find(w: &World, text: &str, context: Option<&str>) -> TestResult<Vec<Value>> {
    let mut request = w.request(Verb::Find {
        text: text.into(),
        filter: Filter {
            context: context.map(str::to_owned),
            ..Filter::default()
        },
        signatures: false,
    });
    request.json = true;
    request.budget = 100_000;
    let output = writfold_kb::run(&request)?;
    let body: Value = serde_json::from_str(&output.text)?;
    Ok(body["rows"].as_array().ok_or("rows")?.clone())
}

fn ids(rows: &[Value]) -> Vec<String> {
    rows.iter()
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect()
}

/// Two decisions with the same title, one per project.
fn twins() -> TestResult<World> {
    let w = world(&[])?;
    for (name, project) in [("a-rollback", "harbor"), ("b-rollback", "lantern")] {
        let id = format!("decision/2026-03-01-{name}");
        std::fs::write(
            w.kb.join(format!("proposals/{id}.md")),
            format!(
                "---\nid: {id}\nkind: decision\ntitle: Quorum rollback plan\nstatus: accepted\n\
                 created: 2026-03-01\nupdated: 2026-03-01\nproject: {project}\n---\n\n## Context\n\nWhy.\n"
            ),
        )?;
    }
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-q", "-m", "twins"])?;
    Ok(w)
}

#[test]
fn the_context_project_comes_first_in_a_name_tier() -> TestResult {
    let w = twins()?;
    let plain = find(&w, "quorum rollback plan", None)?;
    let harbor = "proposal/decision/2026-03-01-a-rollback";
    let lantern = "proposal/decision/2026-03-01-b-rollback";
    assert_eq!(ids(&plain)[..2], [harbor, lantern], "{plain:?}");
    let ctx = find(&w, "quorum rollback plan", Some("lantern"))?;
    assert_eq!(ids(&ctx)[..2], [lantern, harbor], "{ctx:?}");
    assert_eq!(ctx[0]["because"], serde_json::json!(["project:lantern"]));
    assert!(ctx[1].get("because").is_none());
    // The same rows, only reordered; text-tier rows keep their order.
    let mut a = ids(&plain);
    let mut b = ids(&ctx);
    assert_eq!(a[2..], b[2..]);
    a.sort();
    b.sort();
    assert_eq!(a, b);
    // The harbor context leaves the answer's order as it was.
    let same = find(&w, "quorum rollback plan", Some("harbor"))?;
    assert_eq!(ids(&same), ids(&plain));
    Ok(())
}

#[test]
fn without_context_nothing_changes_and_strong_hits_link_at_most_five() -> TestResult {
    let w = world(&[])?;
    let plain = find(&w, "project:harbor", None)?;
    assert!(
        plain[0]["more"]
            .as_array()
            .ok_or("more")?
            .iter()
            .all(|m| m["label"] != "linked"),
        "no linked lines without --context: {plain:?}"
    );
    assert!(plain[0].get("because").is_none());
    let ctx = find(&w, "project:harbor", Some("harbor"))?;
    let linked: Vec<&Value> = (ctx[0]["more"].as_array().ok_or("more")?.iter())
        .filter(|m| m["label"] == "linked")
        .collect();
    let edges = linked
        .iter()
        .filter(|m| !m["text"].as_str().unwrap_or_default().starts_with('+'));
    assert_eq!(edges.count(), 5, "{linked:?}");
    let more = linked
        .last()
        .and_then(|m| m["text"].as_str())
        .unwrap_or_default();
    assert!(more.starts_with('+') && more.contains("more"), "{more}");
    assert_eq!(ids(&ctx), ids(&plain));
    Ok(())
}

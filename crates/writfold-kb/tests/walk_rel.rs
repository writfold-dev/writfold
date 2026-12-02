//! `context --rel`, `impact --rel` and `kb path` (#312): a walk restricted
//! to named relations, and a shortest path whose "none" needs a complete
//! walk. Every printed path first passed the proved `walk::chain`.
mod support;

use support::vocab::{link, put_asset};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::verbs::impact::Direction;

/// a -depends-on-> b -depends-on-> c, and a -owned-by-> c.
fn graph() -> TestResult<World> {
    let w = world(&[])?;
    for id in ["n-a", "n-b", "n-c", "n-d"] {
        put_asset(&w, id, "", "active")?;
    }
    link(&w, "depends-on", "n-a", "n-b")?;
    link(&w, "depends-on", "n-b", "n-c")?;
    link(&w, "owned-by", "n-a", "n-c")?;
    Ok(w)
}

fn path(from: &str, to: &str, rels: &[&str], direction: Direction, depth: usize) -> Verb {
    Verb::Path {
        from: from.into(),
        to: to.into(),
        rels: rels.iter().map(|r| (*r).to_owned()).collect(),
        direction,
        depth,
    }
}

fn run(w: &World, verb: Verb) -> TestResult<(String, u8)> {
    w.run(&w.request(verb))
}

fn hops(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.starts_with("hop ")).collect()
}

#[test]
fn a_path_is_found_and_each_hop_cites_its_link() -> TestResult {
    let w = graph()?;
    let (text, exit) = run(&w, path("n-a", "n-c", &["depends-on"], Direction::Out, 6))?;
    assert_eq!(exit, 0, "{text}");
    let rows = hops(&text);
    assert_eq!(rows.len(), 2, "{text}");
    assert!(
        rows[0].starts_with(
            "hop n-a depends-on n-b @inventory/relationships/depends-on__n-a__n-b.json:"
        ),
        "{text}"
    );
    assert!(rows[1].starts_with("hop n-b depends-on n-c @"), "{text}");
    assert!(
        text.contains(" hops=2 ") && text.contains(" path=found "),
        "{text}"
    );
    Ok(())
}

#[test]
fn the_relation_filter_changes_the_shortest_path() -> TestResult {
    let w = graph()?;
    let (all, _) = run(&w, path("n-a", "n-c", &[], Direction::Out, 6))?;
    assert_eq!(hops(&all).len(), 1, "{all}");
    assert!(hops(&all)[0].starts_with("hop n-a owned-by n-c"), "{all}");
    let (owned, _) = run(&w, path("n-a", "n-c", &["owned-by"], Direction::Out, 6))?;
    assert_eq!(hops(&owned).len(), 1, "{owned}");
    let (deps, _) = run(&w, path("n-a", "n-c", &["depends-on"], Direction::Out, 6))?;
    assert_eq!(hops(&deps).len(), 2, "{deps}");
    Ok(())
}

#[test]
fn none_is_said_only_when_the_walk_was_complete() -> TestResult {
    let w = graph()?;
    let (text, exit) = run(&w, path("n-c", "n-a", &["depends-on"], Direction::Out, 6))?;
    assert!(hops(&text).is_empty(), "{text}");
    assert!(text.contains(" path=none "), "{text}");
    assert!(
        text.contains("coverage=complete") && text.contains(" frontier=0 "),
        "{text}"
    );
    assert_eq!(exit, 0, "{text}");
    // Against the links the path is there.
    let (back, _) = run(&w, path("n-c", "n-a", &["depends-on"], Direction::In, 6))?;
    assert_eq!(hops(&back).len(), 2, "{back}");
    assert!(hops(&back)[0].contains(" !against"), "{back}");
    Ok(())
}

#[test]
fn an_incomplete_walk_is_unknown_not_none() -> TestResult {
    let w = graph()?;
    let (text, exit) = run(&w, path("n-a", "n-c", &["depends-on"], Direction::Out, 1))?;
    assert!(hops(&text).is_empty(), "{text}");
    assert!(
        text.contains("answer=unknown reason=walk-incomplete"),
        "{text}"
    );
    assert!(text.contains(" path=unknown "), "{text}");
    assert_eq!(exit, 2, "{text}");
    Ok(())
}

#[test]
fn an_unconnected_node_is_none_when_complete() -> TestResult {
    let w = graph()?;
    let mut request = w.request(path("n-a", "n-d", &[], Direction::Both, 6));
    request.json = true;
    let (text, _) = w.run(&request)?;
    let body: serde_json::Value = serde_json::from_str(&text)?;
    assert_eq!(body["trailer"]["path"], "none", "{text}");
    Ok(())
}

#[test]
fn path_json_carries_the_walked_edge() -> TestResult {
    let w = graph()?;
    let mut request = w.request(path("n-a", "n-c", &["depends-on"], Direction::Out, 6));
    request.json = true;
    let (text, _) = w.run(&request)?;
    let body: serde_json::Value = serde_json::from_str(&text)?;
    assert_eq!(body["verb"], "path");
    let rows = body["rows"].as_array().ok_or("rows")?;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["kind"], "hop");
    assert_eq!(rows[0]["edge"]["from"], "n-a");
    assert_eq!(rows[0]["edge"]["to"], "n-b");
    assert_eq!(rows[0]["edge"]["rel"], "depends-on");
    assert_eq!(body["trailer"]["path"], "found");
    assert_eq!(body["trailer"]["counts"]["hops"], 2);
    Ok(())
}

#[test]
fn an_unknown_end_is_unknown() -> TestResult {
    let w = graph()?;
    let (text, exit) = run(&w, path("n-a", "no-such", &[], Direction::Out, 6))?;
    assert!(text.contains("answer=unknown"), "{text}");
    assert_eq!(exit, 2, "{text}");
    Ok(())
}

fn rows_of(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with(' '))
        .collect()
}

#[test]
fn impact_rel_follows_only_the_named_relations() -> TestResult {
    let w = graph()?;
    let narrowed = |rels: &[&str]| Verb::Narrowed {
        rels: rels.iter().map(|r| (*r).to_owned()).collect(),
        verb: Box::new(Verb::Impact {
            target: "n-a".into(),
            depth: 3,
            direction: Direction::Out,
            inferred: false,
            manifest: None,
        }),
    };
    let (owned, _) = run(&w, narrowed(&["owned-by"]))?;
    let walked = rows_of(&owned).join("\n");
    assert!(
        walked.contains("n-a owned-by n-c") && !walked.contains("depends-on"),
        "{owned}"
    );
    assert!(
        owned.contains("only the relations owned-by are followed"),
        "{owned}"
    );
    let (deps, _) = run(&w, narrowed(&["depends-on"]))?;
    let walked = rows_of(&deps).join("\n");
    assert!(
        walked.contains("n-a depends-on n-b") && walked.contains("n-b depends-on n-c"),
        "{deps}"
    );
    assert!(!walked.contains("owned-by"), "{deps}");
    let (typo, _) = run(&w, narrowed(&["depend-on"]))?;
    assert!(
        typo.contains("no link of relation depend-on is in the KB"),
        "{typo}"
    );
    Ok(())
}

#[test]
fn context_rel_follows_only_the_named_relations() -> TestResult {
    let w = graph()?;
    let narrowed = |rels: &[&str]| Verb::Narrowed {
        rels: rels.iter().map(|r| (*r).to_owned()).collect(),
        verb: Box::new(Verb::Context {
            target: "n-a".into(),
            depth: 1,
        }),
    };
    let (text, _) = run(&w, narrowed(&["depends-on"]))?;
    assert!(text.contains("n-b") && !text.contains("n-c"), "{text}");
    let (text, _) = run(&w, narrowed(&["owned-by"]))?;
    assert!(text.contains("n-c") && !text.contains("n-b"), "{text}");
    Ok(())
}

//! `find --where EXPR` and `delta --where EXPR` (#311, #314): each
//! operator, a subkind by `is_a`, a negation that stays unknown, a file
//! that did not read (unknown, never none), a typed field with no
//! coercion, `out:` and `in:`, and the error before any query runs.
mod support;

use serde_json::Value;
use support::vocab::{put, put_kind};
use support::{TestResult, World, git, world};
use writfold_kb::Verb;
use writfold_kb::delta::DeltaVerb;

/// A world with no assets or relationships of its own, and a vocabulary
/// with a database, its subkind, and a service with typed fields.
fn declared() -> TestResult<World> {
    let w = world(&[])?;
    for dir in ["inventory/assets", "inventory/relationships"] {
        for entry in std::fs::read_dir(w.kb.join(dir))? {
            std::fs::remove_file(entry?.path())?;
        }
    }
    put_kind(&w, "database", "")?;
    put_kind(&w, "postgres-database", "is_a = \"database\"\n")?;
    let fields = "\n[field.latency_budget_ms]\ntype = \"integer\"\n\n[field.criticality]\ntype = \"string\"\n";
    put_kind(&w, "service", fields)?;
    Ok(w)
}

fn asset(w: &World, id: &str, kind: &str, more: &str) -> TestResult {
    let text = format!(
        "{{\"id\": \"{id}\", \"kind\": \"{kind}\", \"name\": \"{id}\", \"lifecycle\": \"active\"{more}}}\n"
    );
    put(w, &format!("inventory/assets/{id}.json"), &text)
}

fn link(w: &World, ty: &str, from: &str, to: &str) -> TestResult {
    support::vocab::link(w, ty, from, to)
}

fn run(w: &World, expr: &str) -> TestResult<(Value, u8)> {
    let mut request = w.request(Verb::FindWhere {
        expr: expr.into(),
        want: None,
    });
    request.json = true;
    request.budget = writfold_kb::MAX_BUDGET;
    let out = writfold_kb::run(&request)?;
    Ok((serde_json::from_str(&out.text)?, out.exit))
}

fn ids(body: &Value) -> Vec<String> {
    let rows = body["rows"].as_array().cloned().unwrap_or_default();
    rows.iter()
        .map(|r| r["id"].as_str().unwrap_or_default().to_owned())
        .collect()
}

fn found(w: &World, expr: &str) -> TestResult<Vec<String>> {
    Ok(ids(&run(w, expr)?.0))
}

fn refused(w: &World, expr: &str) -> String {
    let request = w.request(Verb::FindWhere {
        expr: expr.into(),
        want: None,
    });
    (writfold_kb::run(&request).err())
        .map(|e| e.to_string())
        .unwrap_or_default()
}

fn via(body: &Value, id: &str) -> Value {
    let rows = body["rows"].as_array().cloned().unwrap_or_default();
    let row = rows.iter().find(|r| r["id"] == id).cloned();
    let more = row.and_then(|r| r["more"].as_array().cloned());
    let more = more.unwrap_or_default();
    more.into_iter()
        .find(|m| m["label"] == "via")
        .unwrap_or_default()
}

#[test]
fn each_operator_compares_integers() -> TestResult {
    let w = declared()?;
    for (id, ms) in [("s-100", 100), ("s-250", 250), ("s-400", 400)] {
        let more = format!(", \"latency_budget_ms\": {ms}, \"criticality\": \"high\"");
        asset(&w, id, "service", &more)?;
    }
    for (expr, want) in [
        ("latency_budget_ms=250", vec!["s-250"]),
        ("latency_budget_ms<=250", vec!["s-100", "s-250"]),
        ("latency_budget_ms>=250", vec!["s-250", "s-400"]),
        ("latency_budget_ms<250", vec!["s-100"]),
        ("latency_budget_ms>250", vec!["s-400"]),
        (
            "criticality=high latency_budget_ms>100 latency_budget_ms<400",
            vec!["s-250"],
        ),
        (
            "has:criticality state:active kind:service",
            vec!["s-100", "s-250", "s-400"],
        ),
        ("state:retired,planned", vec![]),
    ] {
        assert_eq!(found(&w, expr)?, want, "{expr}");
    }
    Ok(())
}

#[test]
fn a_typed_field_has_no_coercion() -> TestResult {
    let w = declared()?;
    asset(&w, "as-int", "service", ", \"latency_budget_ms\": 250")?;
    asset(&w, "as-text", "service", ", \"latency_budget_ms\": \"250\"")?;
    assert_eq!(found(&w, "latency_budget_ms<=250")?, ["as-int"]);
    assert_eq!(found(&w, "latency_budget_ms=250")?, ["as-int"]);
    assert_eq!(found(&w, "latency_budget_ms=\"250\"")?, ["as-text"]);
    Ok(())
}

#[test]
fn a_subkind_matches_through_is_a_and_says_why() -> TestResult {
    let w = declared()?;
    asset(&w, "plain-db", "database", "")?;
    asset(&w, "pg-db", "postgres-database", "")?;
    asset(&w, "api", "service", "")?;
    assert_eq!(found(&w, "is:database")?, ["pg-db", "plain-db"]);
    assert_eq!(found(&w, "is:postgres-database")?, ["pg-db"]);
    assert_eq!(found(&w, "kind:database")?, ["plain-db"]);
    let (body, exit) = run(&w, "is:database")?;
    assert_eq!(exit, 0);
    let line = via(&body, "pg-db");
    assert_eq!(line["text"], "postgres-database is a database");
    assert_eq!(
        line["path"],
        ".writfold/vocabulary/kinds/postgres-database.toml"
    );
    assert_eq!(via(&body, "plain-db")["text"], "kind database");
    assert_eq!(body["trailer"]["counts"]["matched"], 2);
    Ok(())
}

#[test]
fn not_keeps_a_doubt_a_doubt() -> TestResult {
    let w = declared()?;
    asset(&w, "pg-db", "postgres-database", "")?;
    asset(&w, "api", "service", "")?;
    // A kind whose definition does not read: under `is_is_reach` (#1814), "no"
    // requires every kind file read, so `!is:database` leaves both `api` and
    // `mystery` undecided and names the unread file, while `is:database` still
    // matches `pg-db` via its read path.
    put(
        &w,
        ".writfold/vocabulary/kinds/broken.toml",
        "this is not toml\n",
    )?;
    asset(&w, "mystery", "broken", "")?;
    let (body, exit) = run(&w, "!is:database")?;
    assert_eq!(ids(&body), Vec::<String>::new());
    assert_eq!(body["trailer"]["counts"]["undecided"], 2);
    assert_eq!(exit, 2, "an undecided record makes the listing partial");
    let notes = body["notes"].to_string();
    assert!(notes.contains("kinds/broken.toml"), "{notes}");
    assert_eq!(found(&w, "is:database")?, ["pg-db"]);
    // Only the unknown record is left: unknown, never none.
    let (body, exit) = run(&w, "!is:service !is:postgres-database")?;
    assert_eq!(ids(&body), Vec::<String>::new());
    assert_eq!(body["trailer"]["answer"], "unknown");
    assert_eq!(body["trailer"]["reason"], "undecided");
    assert_eq!(exit, 2);
    Ok(())
}

#[test]
fn none_is_told_only_when_every_file_read() -> TestResult {
    let w = declared()?;
    asset(&w, "api", "service", "")?;
    let (body, exit) = run(&w, "is:database")?;
    assert_eq!(
        (body["trailer"]["answer"].as_str(), exit),
        (Some("none"), 0),
        "{body}"
    );
    // A record file that does not parse may be the database.
    put(&w, "inventory/assets/torn.json", "{ \"id\": \"torn\", \n")?;
    let (body, exit) = run(&w, "is:database")?;
    assert_eq!(body["trailer"]["answer"], "unknown");
    assert_eq!(body["trailer"]["reason"], "incomplete");
    assert_eq!(exit, 2);
    asset(&w, "pg-db", "postgres-database", "")?;
    let (body, exit) = run(&w, "is:database")?;
    assert_eq!(
        ids(&body),
        ["pg-db"],
        "a row shown is a witness whatever else did not read"
    );
    assert_eq!(exit, 2, "coverage is partial");
    Ok(())
}

#[test]
fn links_are_read_from_the_edges_in_either_direction() -> TestResult {
    let w = declared()?;
    for id in ["a", "b", "c"] {
        asset(&w, id, "service", "")?;
    }
    link(&w, "depends-on", "a", "b")?;
    assert_eq!(found(&w, "out:depends-on")?, ["a"]);
    assert_eq!(found(&w, "in:depends-on")?, ["b"]);
    assert_eq!(found(&w, "out:depends-on=b")?, ["a"]);
    assert_eq!(found(&w, "in:depends-on=a")?, ["b"]);
    assert_eq!(found(&w, "out:depends-on=c")?, Vec::<String>::new());
    assert_eq!(found(&w, "!out:depends-on")?, ["b", "c"]);
    let (body, _) = run(&w, "out:depends-on=b")?;
    let line = via(&body, "a");
    assert_eq!(line["text"], "a depends-on b");
    assert_eq!(
        line["path"],
        "inventory/relationships/depends-on__a__b.json"
    );
    Ok(())
}

#[test]
fn a_missing_link_needs_every_relationship_read_and_resolved() -> TestResult {
    let w = declared()?;
    for id in ["a", "b", "c"] {
        asset(&w, id, "service", "")?;
    }
    link(&w, "depends-on", "a", "b")?;
    // c depends on something that is no record here: its link exists.
    link(&w, "depends-on", "c", "ghost")?;
    let (body, exit) = run(&w, "!out:depends-on")?;
    assert_eq!(ids(&body), ["b"]);
    assert_eq!(body["trailer"]["counts"]["undecided"], 1);
    assert_eq!(exit, 2);
    // A broken canonical relationship file bounds its doubt to `a` (#1757):
    // `b` and `c` stay told to lack `owned-by`.
    put(
        &w,
        "inventory/relationships/owned-by__a__team.json",
        "{ \"type\": \n",
    )?;
    let (body, exit) = run(&w, "!out:owned-by")?;
    assert_eq!(ids(&body), ["b", "c"]);
    assert_eq!(body["trailer"]["counts"]["undecided"], 1);
    assert_eq!(exit, 2);
    // A broken non-canonical relationship file leaves everyone undecided.
    put(&w, "inventory/relationships/broken.json", "{ \"type\": \n")?;
    let (body, exit) = run(&w, "!out:owned-by")?;
    assert_eq!(ids(&body), Vec::<String>::new());
    assert_eq!(body["trailer"]["answer"], "unknown");
    assert_eq!(exit, 2);
    Ok(())
}

#[test]
fn a_name_nothing_declares_is_refused_with_its_column() -> TestResult {
    let w = declared()?;
    let said = refused(&w, "state:active is:databse");
    assert!(
        said.contains("column 17") && said.contains("did you mean `database`?"),
        "{said}"
    );
    let said = refused(&w, "latency_budget=5");
    assert!(
        said.contains("column 1") && said.contains("did you mean `latency_budget_ms`?"),
        "{said}"
    );
    let said = refused(&w, "out:depnds-on");
    assert!(
        said.contains("relation") && said.contains("did you mean `depends-on`?"),
        "{said}"
    );
    assert!(refused(&w, "is:database !").contains("column 14"));
    // No vocabulary at all: a kind is not declared.
    let bare = world(&[])?;
    let said = refused(&bare, "is:database");
    assert!(said.contains("declares no vocabulary"), "{said}");
    Ok(())
}

#[test]
fn fit_tells_only_what_it_can() -> TestResult {
    let w = declared()?;
    asset(&w, "api", "service", "")?;
    asset(&w, "odd", "nothing-declared", "")?;
    assert_eq!(found(&w, "fit:misfit")?, ["odd"]);
    assert_eq!(found(&w, "fit:fits")?, ["api"]);
    Ok(())
}

fn delta(w: &World, since: &str, expr: &str) -> TestResult<(Value, u8)> {
    let verb = DeltaVerb::Narrowed(Box::new(DeltaVerb::Since(since.into())), expr.into());
    let mut request = w.request(Verb::Delta(verb));
    request.json = true;
    request.budget = writfold_kb::MAX_BUDGET;
    let out = writfold_kb::run(&request)?;
    Ok((serde_json::from_str(&out.text)?, out.exit))
}

#[test]
fn delta_where_keeps_the_changed_records_that_match() -> TestResult {
    let w = declared()?;
    asset(&w, "old-db", "postgres-database", "")?;
    let head = git(&w.kb, &["rev-parse", "HEAD"])?.trim().to_owned();
    asset(&w, "new-db", "postgres-database", "")?;
    asset(&w, "new-api", "service", "")?;
    put(&w, "notes/readme.md", "# notes\n")?;
    let (body, exit) = delta(&w, &head, "is:database")?;
    assert_eq!(ids(&body), ["new-db"]);
    assert_eq!(exit, 0, "{body}");
    assert_eq!(body["trailer"]["counts"]["matched"], 1);
    assert_eq!(body["trailer"]["counts"]["changed"], 3);
    let (body, exit) = delta(&w, &head, "is:service state:retired")?;
    assert_eq!(
        (body["trailer"]["answer"].as_str(), exit),
        (Some("none"), 0),
        "{body}"
    );
    Ok(())
}

#[test]
fn delta_where_with_history_that_is_not_here_is_unknown() -> TestResult {
    let w = declared()?;
    let (body, exit) = delta(&w, &"0".repeat(40), "is:database")?;
    assert_eq!(body["trailer"]["answer"], "unknown");
    assert_eq!(body["trailer"]["reason"], "history-not-local");
    assert_eq!(exit, 2);
    let inner = Box::new(DeltaVerb::Since("HEAD".into()));
    let request = w.request(Verb::Delta(DeltaVerb::Narrowed(inner, "is:databse".into())));
    let said = (writfold_kb::run(&request).err())
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(said.contains("did you mean"), "{said}");
    Ok(())
}

/// Plain `find` runs at every session start and is untouched by
/// `--where`: with a vocabulary declared, its answer carries none of the
/// words a listing adds (the `find-*.txt` goldens hold the rest).
#[test]
fn plain_find_is_unchanged() -> TestResult {
    let w = declared()?;
    asset(&w, "pg-db", "postgres-database", "")?;
    let verb = Verb::Find {
        text: "pg-db".into(),
        filter: writfold_kb::verbs::find::Filter::default(),
        signatures: false,
    };
    let (text, exit) = w.run(&w.request(verb))?;
    assert_eq!(exit, 0, "{text}");
    for word in ["matched=", "undecided=", "answer=", "via:"] {
        assert!(!text.contains(word), "{word} in {text}");
    }
    assert!(text.starts_with("asset pg-db [active] pg-db @inventory/assets/pg-db.json:1"));
    Ok(())
}

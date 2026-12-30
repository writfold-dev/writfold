//! Counted relations (#284): `each_from` asks an asset of the relation's
//! `from` kinds for one, some or at most one distinct end. An excess is a
//! witness (misfit) in any universe; a missing end needs every
//! relationship file read; a repeated end counts once; `record link`
//! refuses an excess and never a missing end.
mod support;

use support::vocab::{context, link, put, put_asset, put_kind, put_relation, verb};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::write::Write;
use writfold_kb::write::record::Link;

fn setup(each: &str) -> TestResult<World> {
    let w = world(&[])?;
    put_kind(&w, "service", "")?;
    put_kind(&w, "web-service", "is_a = \"service\"\n")?;
    put_kind(&w, "team", "")?;
    let each = format!("each_from = \"{each}\"\n");
    put_relation(
        &w,
        "owned-by",
        &format!("from = [\"service\"]\nto = [\"team\"]\n{each}"),
    )?;
    put_asset(&w, "team-a", "team", "active")?;
    put_asset(&w, "team-b", "team", "active")?;
    put_asset(&w, "svc", "service", "active")?;
    Ok(w)
}

/// The row of `id` in `vocab check`, or "" when it fits.
fn check_lines(w: &World, id: &str) -> TestResult<String> {
    let (text, _) = verb(
        w,
        Verb::Vocab {
            check: true,
            rule: None,
        },
    )?;
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.contains(&format!("asset {id} ")));
    Ok(match at {
        None => String::new(),
        Some(i) => lines[i..]
            .iter()
            .take_while(|l| l.contains(&format!("asset {id} ")) || l.starts_with("  vocab:"))
            .copied()
            .collect::<Vec<_>>()
            .join("\n"),
    })
}

fn rec_link(w: &World, to: &str) -> TestResult<(String, u8)> {
    let write = Write::Link(Link {
        rel: "owned-by".into(),
        from: "svc".into(),
        to: to.into(),
        ..Link::default()
    });
    w.run(&w.request(Verb::Write(write)))
}

#[test]
fn one_wants_exactly_one_distinct_end() -> TestResult {
    let w = setup("one")?;
    let none = check_lines(&w, "svc")?;
    assert!(none.contains("!vocab=misfit"), "{none}");
    assert!(
        none.contains("owned-by takes one per service; svc has none"),
        "{none}"
    );
    assert!(none.contains("rel-owned-by.vocab:2"), "{none}");
    link(&w, "owned-by", "svc", "team-a")?;
    assert_eq!(check_lines(&w, "svc")?, "");
    link(&w, "owned-by", "svc", "team-b")?;
    let two = check_lines(&w, "svc")?;
    assert!(
        two.contains("owned-by takes one per service; svc has 2: team-a, team-b"),
        "{two}"
    );
    Ok(())
}

#[test]
fn a_repeated_link_to_one_end_counts_once() -> TestResult {
    let w = setup("one")?;
    put(
        &w,
        "inventory/assets/team-a.json",
        "{\"id\": \"team-a\", \"kind\": \"team\", \"lifecycle\": \"active\", \"name\": \"team-a\", \"aliases\": [\"team-a-alias\"]}\n",
    )?;
    link(&w, "owned-by", "svc", "team-a")?;
    let again = "{\"type\": \"owned-by\", \"from\": \"svc\", \"to\": \"team-a-alias\", \"status\": \"confirmed\"}\n";
    put(
        &w,
        "inventory/relationships/owned-by__svc__team-a-alias.json",
        again,
    )?;
    assert_eq!(check_lines(&w, "svc")?, "");
    Ok(())
}

#[test]
fn some_and_at_most_one() -> TestResult {
    let w = setup("some")?;
    assert!(check_lines(&w, "svc")?.contains("takes at least one per service; svc has none"));
    link(&w, "owned-by", "svc", "team-a")?;
    link(&w, "owned-by", "svc", "team-b")?;
    assert_eq!(check_lines(&w, "svc")?, "");
    let w = setup("at-most-one")?;
    assert_eq!(check_lines(&w, "svc")?, "");
    link(&w, "owned-by", "svc", "team-a")?;
    assert_eq!(check_lines(&w, "svc")?, "");
    link(&w, "owned-by", "svc", "team-b")?;
    let said = check_lines(&w, "svc")?;
    assert!(
        said.contains("takes at most one per service; svc has 2"),
        "{said}"
    );
    Ok(())
}

#[test]
fn a_subkind_subject_is_counted() -> TestResult {
    let w = setup("one")?;
    put_asset(&w, "web", "web-service", "active")?;
    let said = check_lines(&w, "web")?;
    assert!(
        said.contains("owned-by takes one per web-service; web has none"),
        "{said}"
    );
    Ok(())
}

#[test]
fn a_retired_link_is_not_an_end() -> TestResult {
    let w = setup("one")?;
    link(&w, "owned-by", "svc", "team-a")?;
    let old = "{\"type\": \"owned-by\", \"from\": \"svc\", \"to\": \"team-b\", \"status\": \"retired\"}\n";
    put(
        &w,
        "inventory/relationships/owned-by__svc__team-b.json",
        old,
    )?;
    assert_eq!(check_lines(&w, "svc")?, "");
    Ok(())
}

#[test]
fn an_unread_relationship_file_is_unknown_not_a_misfit() -> TestResult {
    let w = setup("one")?;
    put(&w, "inventory/relationships/broken.json", "{ not json")?;
    let said = check_lines(&w, "svc")?;
    assert!(said.contains("!vocab=untyped"), "{said}");
    assert!(said.contains("cannot be told"), "{said}");
    // An excess is a witness even so.
    link(&w, "owned-by", "svc", "team-a")?;
    link(&w, "owned-by", "svc", "team-b")?;
    assert!(check_lines(&w, "svc")?.contains("!vocab=misfit"));
    Ok(())
}

#[test]
fn context_judges_the_subject() -> TestResult {
    let w = setup("one")?;
    let (text, _) = context(&w, "svc")?;
    assert!(text.contains("svc has none"), "{text}");
    link(&w, "owned-by", "svc", "team-a")?;
    let (text, _) = context(&w, "svc")?;
    assert!(!text.contains("vocab"), "{text}");
    Ok(())
}

#[test]
fn record_link_refuses_an_excess_and_writes_nothing() -> TestResult {
    let w = setup("one")?;
    // A missing end is never refused: the first link is written.
    let (_, code) = rec_link(&w, "team-a")?;
    assert_eq!(code, 0);
    let error = match writfold_kb::run(&w.request(Verb::Write(Write::Link(Link {
        rel: "owned-by".into(),
        from: "svc".into(),
        to: "team-b".into(),
        ..Link::default()
    })))) {
        Err(error) => error,
        Ok(output) => return Err(format!("expected a refusal, got\n{}", output.text).into()),
    };
    assert_eq!(error.exit_code(), 3);
    let said = error.to_string();
    assert!(
        said.contains("svc already has team-a, so linking team-b would make 2"),
        "{said}"
    );
    assert!(said.contains("rel-owned-by.vocab:2"), "{said}");
    assert!(
        !w.kb
            .join("inventory/relationships/owned-by__svc__team-b.json")
            .exists()
    );
    Ok(())
}

#[test]
fn without_each_from_nothing_is_counted() -> TestResult {
    let w = world(&[])?;
    put_kind(&w, "service", "")?;
    put_kind(&w, "team", "")?;
    put_relation(&w, "owned-by", "from = [\"service\"]\nto = [\"team\"]\n")?;
    put_asset(&w, "team-a", "team", "active")?;
    put_asset(&w, "svc", "service", "active")?;
    assert_eq!(check_lines(&w, "svc")?, "");
    let (text, _) = verb(
        &w,
        Verb::Vocab {
            check: true,
            rule: None,
        },
    )?;
    assert!(!text.contains("owned-by takes"), "{text}");
    assert!(!text.contains("asset svc "), "{text}");
    Ok(())
}

/// A link whose `from` is another name of the asset counts for the asset
/// (#321): the index resolves it, as reads do.
#[test]
fn a_link_from_another_name_counts_for_the_asset() -> TestResult {
    let w = setup("one")?;
    let named = "{\"id\": \"svc-b\", \"kind\": \"service\", \"name\": \"b\", \"owner\": \"team-quay\", \"lifecycle\": \"active\", \"aliases\": [\"bee\"]}\n";
    put(&w, "inventory/assets/svc-b.json", named)?;
    assert!(check_lines(&w, "svc-b")?.contains("svc-b has none"));
    link(&w, "owned-by", "bee", "team-a")?;
    assert_eq!(check_lines(&w, "svc-b")?, "");
    Ok(())
}

/// `each_from` with no `from` judges every asset: a warning at its line.
#[test]
fn each_from_without_from_is_a_warning() -> TestResult {
    let w = world(&[])?;
    put_relation(&w, "owned-by", "to = [\"team\"]\neach_from = \"one\"\n")?;
    let verb = Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
        rename: None,
    };
    let output = writfold_kb::run(&w.request(verb))?;
    let report = output.shown.unwrap_or_default();
    let found: Vec<_> = report
        .diagnostics
        .iter()
        .filter(|d| d.message.contains("has `each_from` and no `from`"))
        .collect();
    assert_eq!(found.len(), 1, "{:?}", report.diagnostics);
    let d = found[0];
    assert_eq!(
        (d.code.to_string().as_str(), d.is_error()),
        ("value.conflict", false)
    );
    assert_eq!(d.at.map(|a| a.line), Some(2), "{d:?}");
    assert!(
        d.help
            .as_deref()
            .is_some_and(|h| h.contains("from = [...]"))
    );
    Ok(())
}

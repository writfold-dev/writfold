//! Argument parsing of `writfold kb`, by example.
use super::{Parsed, parse};
use std::path::PathBuf;
use writfold_kb::verbs::impact::Direction;
use writfold_kb::{Request, Verb};

/// The request `text` parses to, or the message of its refusal.
fn req(text: &str) -> Result<Request, String> {
    let args: Vec<String> = text.split(' ').map(str::to_owned).collect();
    match parse(&args, PathBuf::from("/")) {
        Parsed::Request(request) => Ok(*request),
        Parsed::Usage(message) => Err(message),
        Parsed::Refused(error) => Err(error.to_string()),
        Parsed::Help(_) => Err("help".into()),
    }
}

#[test]
fn verbs_and_flags() -> Result<(), String> {
    let request = req("why batch ledger writes --budget-tokens 200 --json")?;
    assert!(matches!(&request.verb, Verb::Why { text, .. } if text == "batch ledger writes"));
    assert_eq!((request.budget, request.json), (200, true));
    assert!(req("context a b").is_err());
    assert!(req("context a --offline").is_err());
    assert!(req("brief x --all").is_err());
    assert!(req("brief --budget-tokens 0").is_err());
    assert!(req("stale --at abc").is_err());
    let at = req("impact x --depth 2 --at v1");
    assert!(at.is_ok_and(|r| matches!(
        r.verb,
        Verb::At { ref commit, ref verb } if commit == "v1" && matches!(**verb, Verb::Impact { depth: 2, .. })
    )));
    assert!(req("find --where kind=decision --at v1").is_err());
    assert!(req("impact x --direction sideways").is_err());
    assert!(req("impact x --include everything").is_err());
    assert!(req("status x --kind ticket").is_err());
    let listed = req("find --kind decision,ticket --project harbor");
    assert!(listed.is_ok_and(|r| matches!(
        r.verb,
        Verb::Find { signatures: false, ref text, ref filter }
            if text.is_empty() && filter.kinds == ["decision", "ticket"]
    )));
    assert!(req("find").is_err());
    assert!(req("find --project harbor").is_err());
    assert!(req("match fsync took").is_err());
    assert!(req("find --kind signature --signatures").is_err());
    let found = req("find fsync took --signatures");
    assert!(found.is_ok_and(|r| matches!(
        r.verb,
        Verb::Find { signatures: true, ref text, .. } if text == "fsync took"
    )));
    let impact = req("impact harbor-api --depth 3 --direction in --include inferred");
    assert!(impact.is_ok_and(|r| matches!(
        r.verb,
        Verb::Impact {
            depth: 3,
            inferred: true,
            ..
        }
    )));
    assert!(req("index verify").is_ok_and(|r| matches!(r.verb, Verb::IndexVerify)));
    Ok(())
}

#[test]
fn vocab_verbs_and_flags() -> Result<(), String> {
    assert!(req("vocab fmt --stdout").is_ok_and(|r| matches!(
        r.verb,
        Verb::VocabFmt {
            stdout: true,
            check: false,
            toml: false,
        }
    )));
    assert!(req("vocab fmt").is_ok_and(|r| matches!(
        r.verb,
        Verb::VocabFmt {
            stdout: false,
            check: false,
            toml: false,
        }
    )));
    assert!(req("vocab fmt --check").is_ok_and(|r| matches!(
        r.verb,
        Verb::VocabFmt {
            stdout: false,
            check: true,
            toml: false,
        }
    )));
    assert!(req("vocab fmt --toml").is_ok_and(|r| matches!(
        r.verb,
        Verb::VocabFmt {
            stdout: false,
            check: false,
            toml: true,
        }
    )));
    for line in [
        "vocab --stdout",
        "vocab check --stdout",
        "vocab fmt --stdout --check",
        "vocab check --since HEAD --rule same-env",
    ] {
        assert!(req(line).is_err(), "{line}");
    }
    assert!(req("vocab").is_ok_and(|r| matches!(
        r.verb,
        Verb::Vocab {
            check: false,
            rule: None,
        }
    )));
    assert!(req("vocab check").is_ok_and(|r| matches!(
        r.verb,
        Verb::Vocab {
            check: true,
            rule: None,
        }
    )));
    assert!(req("vocab check --rule same-env").is_ok_and(|r| matches!(
        r.verb,
        Verb::Vocab {
            check: true,
            rule: Some(ref name),
        } if name == "same-env"
    )));
    assert!(
        req("vocab check --since HEAD~1")
            .is_ok_and(|r| matches!(r.verb, Verb::VocabSince { since } if since == "HEAD~1"))
    );
    assert!(req("vocab --since HEAD").is_err());
    assert!(req("status x --set y --since HEAD").is_err());
    assert!(req("vocab list").is_err());
    assert!(req("vocab next svc-1 --run r1").is_ok_and(|r| matches!(
        r.verb,
        Verb::VocabNext { ref id, run: Some(_), .. } if id == "svc-1"
    )));
    assert!(req("vocab next").is_err());
    assert!(req("vocab --run r1").is_err());
    assert!(req("vocab check --repo x").is_err());
    Ok(())
}

#[test]
fn walks_take_relations() -> Result<(), String> {
    let path = req("path a b --rel depends-on,owned-by --depth 4");
    assert!(path.is_ok_and(|r| matches!(
        r.verb,
        Verb::Path { ref rels, depth: 4, direction: Direction::Out, .. }
            if rels == &["depends-on", "owned-by"]
    )));
    assert!(req("path a").is_err());
    assert!(req("path a b --include inferred").is_err());
    let context = req("context a --rel depends-on");
    assert!(context.is_ok_and(|r| matches!(
        r.verb,
        Verb::Narrowed { ref rels, ref verb } if rels == &["depends-on"]
            && matches!(**verb, Verb::Context { .. })
    )));
    let impact = req("impact a --rel owned-by --direction in");
    assert!(impact.is_ok_and(|r| matches!(
        r.verb,
        Verb::Narrowed { ref verb, .. } if matches!(**verb, Verb::Impact { direction: Direction::In, .. })
    )));
    assert!(req("impact a --rel ,").is_err());
    assert!(req("find x --rel y").is_err());
    assert!(req("uses a --rel y").is_err());
    assert_eq!(req("brief --help").err().as_deref(), Some("help"));
    Ok(())
}

#[test]
fn where_takes_an_expression_and_nothing_else() -> Result<(), String> {
    let found = req("find --where is:database");
    assert!(
        found
            .is_ok_and(|r| matches!(r.verb, Verb::FindWhere { expr, .. } if expr == "is:database"))
    );
    assert!(req("find flush --where is:database").is_err());
    assert!(req("find --where is:database --kind asset").is_err());
    assert!(req("find --where is:database --limit 3").is_err());
    assert!(req("find --where is:database --eval").is_err());
    assert!(req("match --where is:database").is_err());
    assert!(req("context x --where is:database").is_err());
    let delta = req("delta --since HEAD --where is:database");
    assert!(delta.is_ok_and(|r| matches!(r.verb, Verb::Delta(_))));
    assert!(req("delta --mark a --where is:database").is_err());
    assert!(req("delta --where is:database").is_err());
    Ok(())
}

#[test]
fn expect_is_a_guardrail_flag_of_where_alone() -> Result<(), String> {
    let found = req("find --where is:database --expect none");
    assert!(found.is_ok_and(|r| matches!(
        r.verb,
        Verb::FindWhere {
            want: Some(writfold_kb::Expect::None),
            ..
        }
    )));
    let some = req("find --where is:database --expect some");
    assert!(some.is_ok_and(|r| matches!(
        r.verb,
        Verb::FindWhere {
            want: Some(writfold_kb::Expect::Some),
            ..
        }
    )));
    assert!(req("find --where is:database --expect all").is_err());
    assert!(req("find flush --expect none").is_err());
    assert!(req("find --eval --expect none").is_err());
    assert!(req("delta --since HEAD --where is:database --expect none").is_err());
    Ok(())
}

#[test]
fn the_standards_exports_are_gone_and_impact_keeps_its_manifest() {
    let part = |text: &str| req(text).map(|r| r.verb);
    for bad in [
        "export --shapes",
        "export --graph",
        "export --manifest --json",
        "vocab --shapes",
    ] {
        assert!(req(bad).is_err(), "{bad}");
    }
    let impact = part("impact x --manifest m.json");
    assert!(matches!(
        impact,
        Ok(Verb::Impact {
            manifest: Some(_),
            ..
        })
    ));
}

#[test]
fn asset_fields_arrive_separately_before_the_writer_checks_duplicates() -> Result<(), String> {
    use writfold_kb::write::Write;
    let request = req(
        "record --field n:integer=1 asset item --kind lab/db --name Item --field=label:string=,:= --field n:string=1",
    )?;
    assert!(matches!(request.verb, Verb::Write(Write::Asset(a))
        if a.kind == "lab/db" && a.fields.len() == 3));
    // The stricter kind grammar is for field-bearing requests only.
    assert!(req("record asset item --kind db, --name Item").is_ok());
    assert!(req("record asset item --kind db, --name Item --field n:integer=1").is_err());
    Ok(())
}

#[test]
fn vocab_help_prints_the_reference_page_without_a_kb() {
    let args = ["vocab", "help"].map(str::to_owned);
    let done = crate::kb::main(&args, std::path::PathBuf::from("/"));
    assert_eq!((done.code, done.stderr.as_str()), (0, ""));
    assert!(
        done.stdout
            .starts_with("# The vocabulary language on one page")
    );
}

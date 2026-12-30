//! A relation's `pairs` (#941): one place `ends` judged by
//! `vocab::paired`, the write refused, `each_from` over the left kinds, and
//! the same record fit as `from` and `to` written as every pair of them.
mod support;

use std::collections::BTreeSet;
use support::vocab::{context, link, put_asset, put_kind, put_relation, row_of, verb};
use support::{TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::stale::checker::verb::CheckerVerb;
use writfold_kb::vocab::{load, normal};
use writfold_kb::write::Write;
use writfold_kb::write::record::Link;

const PAIRS: &str = "pairs = [\"repo -> repo\", \"service -> service\"]\n";

fn declared(relation: &str) -> TestResult<World> {
    let w = world(&[])?;
    // The fixture's own records are of kinds this vocabulary does not say.
    for dir in ["inventory/assets", "inventory/relationships"] {
        for entry in std::fs::read_dir(w.kb.join(dir))? {
            std::fs::remove_file(entry?.path())?;
        }
    }
    for (name, extra) in [("repo", ""), ("mono", "is_a = \"repo\"\n"), ("service", "")] {
        put_kind(&w, name, extra)?;
    }
    for (id, kind) in [("repo-a", "repo"), ("mono-b", "mono"), ("svc-a", "service")] {
        put_asset(&w, id, kind, "active")?;
    }
    put_asset(&w, "loose", "", "active")?;
    put_relation(&w, "depends-on", relation)?;
    Ok(w)
}

/// The fit flag of the one relationship `from -> to`, and its `vocab:`
/// lines, from a link written by hand.
fn judged(w: &World, from: &str, to: &str) -> TestResult<(Option<String>, Vec<String>)> {
    link(w, "depends-on", from, to)?;
    let (all, _) = verb(
        w,
        Verb::Vocab {
            check: true,
            rule: None,
        },
    )?;
    let mut lines = all.lines().skip_while(|l| !l.starts_with("relationship "));
    let row = lines.next().unwrap_or("");
    let flag = row.split(' ').find(|word| word.starts_with("!vocab="));
    let said = lines.take_while(|l| l.starts_with("  vocab:"));
    let said: Vec<String> = said.map(str::to_owned).collect();
    let name = format!("inventory/relationships/depends-on__{from}__{to}.json");
    std::fs::remove_file(w.kb.join(name))?;
    Ok((flag.map(str::to_owned), said))
}

fn written(w: &World, from: &str, to: &str) -> TestResult<String> {
    let ask = Write::Link(Link {
        rel: "depends-on".into(),
        from: from.into(),
        to: to.into(),
        ..Link::default()
    });
    match writfold_kb::run(&w.request(Verb::Write(ask))) {
        Ok(_) => Ok("written".into()),
        Err(e) if e.exit_code() == 3 => Ok(e.to_string()),
        Err(e) => Err(e.into()),
    }
}

#[test]
fn a_link_no_pair_takes_is_a_misfit_and_is_not_written() -> TestResult {
    let w = declared(PAIRS)?;
    let words = "depends-on takes repo -> repo or service -> service, and svc-a -> repo-a is service -> repo";
    let refused = written(&w, "svc-a", "repo-a")?;
    assert!(refused.contains(words), "{refused}");
    assert!(refused.contains("rel-depends-on.vocab:1"), "{refused}");
    let (flag, said) = judged(&w, "svc-a", "repo-a")?;
    assert_eq!(flag.as_deref(), Some("!vocab=misfit"));
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains(words), "{said:?}");
    // A subkind at either end.
    for (from, to) in [
        ("mono-b", "repo-a"),
        ("repo-a", "mono-b"),
        ("svc-a", "svc-a"),
    ] {
        assert_eq!(judged(&w, from, to)?, (None, Vec::new()), "{from} {to}");
    }
    // An end with no kind is not told, unless the other fits no pair.
    for from in ["repo-a", "gone", "loose"] {
        let (flag, said) = judged(&w, from, "nowhere")?;
        assert_eq!(flag.as_deref(), Some("!vocab=untyped"), "{from}: {said:?}");
        assert!(said[0].contains("cannot be told: "), "{said:?}");
    }
    let (flag, _) = judged(&w, "loose", "repo-a")?;
    assert_eq!(flag.as_deref(), Some("!vocab=untyped"));
    put_asset(&w, "team-a", "team", "active")?;
    put_kind(&w, "team", "")?;
    let (flag, said) = judged(&w, "gone", "team-a")?;
    assert_eq!(flag.as_deref(), Some("!vocab=misfit"), "{said:?}");
    assert!(said[0].contains("fits no pair: gone"), "{said:?}");
    let refused = written(&w, "repo-a", "loose")?;
    assert!(refused.contains("cannot be told"), "{refused}");
    assert_eq!(written(&w, "repo-a", "mono-b")?, "written");
    Ok(())
}

/// The `vocab=` flag of every relationship that does not fit, by the file
/// of its record.
fn flags(w: &World) -> TestResult<BTreeSet<(String, String)>> {
    let mut request = w.request(Verb::Vocab {
        check: true,
        rule: None,
    });
    request.budget = writfold_kb::MAX_BUDGET;
    let all = writfold_kb::run(&request)?.text;
    assert!(all.contains("omitted=0"), "{all}");
    let rows = all.lines().filter(|l| l.starts_with("relationship "));
    Ok(rows
        .filter_map(|row| {
            let at = row.split(' ').find(|word| word.starts_with('@'))?;
            let flag = row.split(' ').find(|word| word.starts_with("!vocab="))?;
            Some((at.to_owned(), flag.to_owned()))
        })
        .collect())
}

/// `from = F`, `to = T` and every pair of `F` and `T` judge each link the
/// same (`Calculus.paired_product`, at the reader).
#[test]
fn pairs_of_every_two_are_from_and_to() -> TestResult {
    let kinds = ["repo", "mono", "service"];
    let targets = ["repo-a", "mono-b", "svc-a", "loose", "gone"];
    let lists: [&[usize]; 4] = [&[0], &[1], &[0, 2], &[1, 2]];
    let w = declared("")?;
    for from in targets {
        for to in targets {
            link(&w, "depends-on", from, to)?;
        }
    }
    let quoted = |list: &[usize]| {
        let words: Vec<String> = list.iter().map(|k| format!("\"{}\"", kinds[*k])).collect();
        words.join(", ")
    };
    let mut seen = BTreeSet::new();
    for f in lists {
        for t in lists {
            let pairs: Vec<String> = (f.iter())
                .flat_map(|a| t.iter().map(move |b| (kinds[*a], kinds[*b])))
                .map(|(a, b)| format!("\"{a} -> {b}\""))
                .collect();
            let apart = format!("from = [{}]\nto = [{}]\n", quoted(f), quoted(t));
            put_relation(&w, "depends-on", &apart)?;
            let left = flags(&w)?;
            let together = format!("pairs = [{}]\n", pairs.join(", "));
            put_relation(&w, "depends-on", &together)?;
            assert_eq!(left, flags(&w)?, "{together}");
            seen.extend(left.into_iter().map(|(_, flag)| flag));
        }
    }
    // Misfit and untyped were both met, beside the links that fit.
    assert_eq!(seen.len(), 2, "{seen:?}");
    Ok(())
}

#[test]
fn each_from_asks_the_left_kinds() -> TestResult {
    let w = declared("pairs = [\"repo -> service\"]\neach_from = \"one\"\n")?;
    let (all, _) = verb(
        &w,
        Verb::Vocab {
            check: true,
            rule: None,
        },
    )?;
    let asked = |id: &str| {
        let row = all.lines().find(|l| l.starts_with(&format!("asset {id} ")));
        row.is_some_and(|row| row.contains("!vocab=misfit"))
    };
    assert!(asked("repo-a") && asked("mono-b"), "{all}");
    assert!(!asked("svc-a"), "{all}");
    Ok(())
}

#[test]
fn a_relation_with_pairs_is_listed_and_has_no_from() -> TestResult {
    let w = declared(PAIRS)?;
    let (text, _) = verb(
        &w,
        Verb::Vocab {
            check: false,
            rule: None,
        },
    )?;
    assert!(text.contains("repo -> repo, service -> service"), "{text}");
    let vocabulary = load(&w.kb).ok_or("no vocabulary")?;
    let body = normal::document(&vocabulary);
    let relations = body["relations"].as_array().cloned().unwrap_or_default();
    let entry = relations.iter().find(|r| r["name"] == "depends-on");
    let entry = entry.ok_or("no depends-on")?;
    assert_eq!(
        entry["pairs"][0],
        serde_json::json!({"from": "repo", "to": "repo"})
    );
    assert!(entry.get("from").is_none() && entry.get("to").is_none());
    // A link's row is read through context too.
    link(&w, "depends-on", "svc-a", "repo-a")?;
    let (text, _) = context(&w, "svc-a")?;
    assert!(!row_of(&text, "svc-a").is_empty(), "{text}");
    Ok(())
}

/// `#end:from` and `#end:to` name nothing on a relation with `pairs`.
#[test]
fn an_end_of_a_relation_with_pairs_is_no_citation() -> TestResult {
    let w = declared(PAIRS)?;
    let make = |id: &str| {
        let ask = Verb::Checker(CheckerVerb::Make {
            kind: "vocab".into(),
            fields: vec![("id".into(), id.into())],
        });
        w.run(&w.request(ask))
    };
    assert!(make("relation:depends-on").is_ok());
    for end in ["from", "to"] {
        let made = make(&format!("relation:depends-on#end:{end}"));
        assert!(made.is_err(), "{made:?}");
    }
    Ok(())
}

/// Why the printed page may write one pair as `a -> b` (#1761): every
/// link fits, is written and is counted as with `from` and `to`. Only the
/// words of a refusal and the `#end:` citations tell the two apart.
#[test]
fn one_pair_judges_and_counts_as_from_and_to() -> TestResult {
    let each = "each_from = \"at-most-one\"\n";
    let ends = format!("from = [\"repo\"]\nto = [\"service\"]\n{each}");
    let pair = format!("pairs = [\"repo -> service\"]\n{each}");
    let (ends, pair) = (declared(&ends)?, declared(&pair)?);
    let records = ["repo-a", "mono-b", "svc-a", "loose", "nowhere"];
    for from in records {
        for to in records {
            let (one, other) = (judged(&ends, from, to)?, judged(&pair, from, to)?);
            assert_eq!(one.0, other.0, "{from} -> {to}");
        }
    }
    put_asset(&ends, "svc-b", "service", "active")?;
    put_asset(&pair, "svc-b", "service", "active")?;
    for (from, to) in [
        ("svc-a", "repo-a"),
        ("repo-a", "svc-a"),
        ("repo-a", "svc-b"),
    ] {
        let took = |w| -> TestResult<bool> { Ok(written(w, from, to)? == "written") };
        assert_eq!(took(&ends)?, took(&pair)?, "{from} -> {to}");
    }
    let summary = |w| -> TestResult<String> {
        let (text, _) = verb(
            w,
            Verb::Vocab {
                check: true,
                rule: None,
            },
        )?;
        let trailer = text.lines().last().unwrap_or_default();
        let counts = trailer.split(' ').filter(|word| {
            ["vocabulary=", "judged=", "fits=", "misfit=", "untyped="]
                .iter()
                .any(|key| word.starts_with(key))
        });
        Ok(counts.collect::<Vec<_>>().join(" "))
    };
    assert_eq!(summary(&ends)?, summary(&pair)?);
    Ok(())
}

/// The lines of `context <reference>` under `words`.
fn shown(w: &World, reference: &str, words: &[&str]) -> TestResult<Vec<String>> {
    let (text, _) = context(w, reference)?;
    let lines = text.lines().map(str::trim);
    let wanted = lines.filter(|l| words.iter().any(|word| l.starts_with(word)));
    Ok(wanted.map(str::to_owned).collect())
}

/// What a relation is said to join is what the judge goes by (#1854):
/// one pair reads as `from` and `to`, several read as pairs, and the
/// relation is listed under every kind that may stand at an end.
#[test]
fn a_relation_of_pairs_is_shown_as_it_judges() -> TestResult {
    let ends = declared("from = [\"repo\"]\nto = [\"service\"]\n")?;
    let one = declared("pairs = [\"repo -> service\"]\n")?;
    let several = declared(PAIRS)?;
    let of = |w: &World| shown(w, "relation:depends-on", &["from", "to", "pairs"]);
    assert_eq!(of(&ends)?, of(&one)?);
    assert_eq!(of(&one)?, ["from: repo", "to: service"]);
    assert_eq!(of(&several)?, ["pairs: repo -> repo, service -> service"]);
    let under = |w: &World, kind: &str| shown(w, &format!("kind:{kind}"), &["relation: depends"]);
    // `mono` is a `repo`.
    for kind in ["repo", "mono", "service"] {
        assert_eq!(under(&ends, kind)?, under(&one, kind)?, "{kind}");
        assert_eq!(under(&several, kind)?.len(), 2, "{kind}");
    }
    assert_eq!(under(&one, "mono")?, ["relation: depends-on (out)"]);
    assert_eq!(under(&one, "service")?, ["relation: depends-on (in)"]);
    Ok(())
}

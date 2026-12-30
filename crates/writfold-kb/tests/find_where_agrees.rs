//! `kb vocab check` and `find --where` say the same of one record (#340,
//! `proofs/Calculus/Where.lean`): a closed link is no link to either (D1),
//! `fit:` is the fit `vocab check` prints, counted relations included
//! (D2), and `has:` reads a key as `required` does (D3). Each case failed
//! on v0.6.0-dev.53.
mod support;

use serde_json::Value;
use support::vocab::{put, put_kind, put_relation};
use support::{TestResult, World, world};
use writfold_kb::{Expect, Verb};

const LIFE: &str = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"tie\"\nstates = [\"explicit\", \"ended\"]\nedges = [\"explicit -> ended\"]\nfinal = [\"ended\"]\n";

/// Services that each take one owning team, with no records yet.
fn owned() -> TestResult<World> {
    let w = world(&[])?;
    for dir in ["inventory/assets", "inventory/relationships"] {
        for entry in std::fs::read_dir(w.kb.join(dir))? {
            std::fs::remove_file(entry?.path())?;
        }
    }
    put_kind(&w, "team", "")?;
    put_kind(&w, "service", "required = [\"owner\"]\n")?;
    let owned_by = "from = [\"service\"]\nto = [\"team\"]\neach_from = \"one\"\n";
    put_relation(&w, "owned-by", owned_by)?;
    record(&w, "platform", "team", "")?;
    Ok(w)
}

fn record(w: &World, id: &str, kind: &str, more: &str) -> TestResult {
    let text = format!("{{\"id\": \"{id}\", \"kind\": \"{kind}\", \"name\": \"{id}\"{more}}}\n");
    put(w, &format!("inventory/assets/{id}.json"), &text)
}

fn tie(w: &World, ty: &str, (from, to): (&str, &str), status: &str) -> TestResult {
    let text = format!(
        "{{\"type\": \"{ty}\", \"from\": \"{from}\", \"to\": \"{to}\", \"status\": \"{status}\"}}\n"
    );
    put(
        w,
        &format!("inventory/relationships/{ty}__{from}__{to}.json"),
        &text,
    )
}

fn find(w: &World, expr: &str, want: Option<Expect>) -> TestResult<(Value, u8)> {
    let mut request = w.request(Verb::FindWhere {
        expr: expr.into(),
        want,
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
    Ok(ids(&find(w, expr, None)?.0))
}

/// The ids `kb vocab check` calls a misfit.
fn misfits(w: &World) -> TestResult<Vec<String>> {
    let (text, _) = w.run(&w.request(Verb::Vocab {
        check: true,
        rule: None,
    }))?;
    let rows = text.lines().filter(|l| l.ends_with("!vocab=misfit"));
    Ok(rows
        .filter_map(|l| l.split(' ').nth(1).map(str::to_owned))
        .collect())
}

#[test]
fn a_closed_link_is_no_link_to_either_reader() -> TestResult {
    let w = owned()?;
    record(&w, "api", "service", ", \"owner\": \"x\"")?;
    record(&w, "web", "service", ", \"owner\": \"x\"")?;
    tie(&w, "owned-by", ("api", "platform"), "closed")?;
    tie(&w, "owned-by", ("web", "platform"), "explicit")?;
    assert_eq!(misfits(&w)?, ["api"]);
    // The guardrail "no service is without an owner" is violated by api.
    let (body, exit) = find(&w, "is:service !out:owned-by", Some(Expect::None))?;
    assert_eq!((ids(&body), exit), (vec!["api".to_owned()], 2), "{body}");
    assert_eq!(body["trailer"]["expect"], "violated");
    assert_eq!(found(&w, "out:owned-by")?, ["web"]);
    assert_eq!(found(&w, "out:owned-by=platform")?, ["web"]);
    // From the team's side, only the live link reaches it.
    tie(&w, "owned-by", ("web", "platform"), "retired")?;
    assert_eq!(found(&w, "in:owned-by")?, Vec::<String>::new());
    let (body, exit) = find(&w, "is:team in:owned-by", Some(Expect::None))?;
    assert_eq!(
        (body["trailer"]["expect"].as_str(), exit),
        (Some("holds"), 0)
    );
    Ok(())
}

#[test]
fn a_final_state_ends_a_link_and_an_unread_lifecycle_tells_nothing() -> TestResult {
    let w = owned()?;
    let owned_by =
        "from = [\"service\"]\nto = [\"team\"]\neach_from = \"one\"\nlifecycle = \"tie\"\n";
    put_relation(&w, "owned-by", owned_by)?;
    put(&w, ".writfold/vocabulary/lifecycles/tie.toml", LIFE)?;
    record(&w, "api", "service", ", \"owner\": \"x\"")?;
    record(&w, "web", "service", ", \"owner\": \"x\"")?;
    tie(&w, "owned-by", ("api", "platform"), "ended")?;
    tie(&w, "owned-by", ("web", "platform"), "explicit")?;
    assert_eq!(misfits(&w)?, ["api"]);
    assert_eq!(found(&w, "!out:owned-by")?, ["api", "platform"]);
    // The lifecycle does not read: a link not closed is not told either way.
    put(&w, ".writfold/vocabulary/lifecycles/tie.toml", "not toml\n")?;
    let (body, exit) = find(&w, "is:service !out:owned-by", Some(Expect::None))?;
    assert_eq!(ids(&body), Vec::<String>::new(), "{body}");
    // A `.vocab` file that does not read drops `whole` across all declarations.
    assert_eq!(body["trailer"]["counts"]["undecided"], 3);
    assert_eq!(
        (body["trailer"]["expect"].as_str(), exit),
        (Some("unknown"), 2)
    );
    Ok(())
}

#[test]
fn fit_is_the_fit_vocab_check_prints() -> TestResult {
    let w = owned()?;
    record(&w, "api", "service", ", \"owner\": \"x\"")?;
    record(&w, "web", "service", ", \"owner\": \"x\"")?;
    tie(&w, "owned-by", ("web", "platform"), "explicit")?;
    assert_eq!(misfits(&w)?, ["api"]);
    let (body, exit) = find(&w, "fit:misfit", None)?;
    assert_eq!((ids(&body), exit), (vec!["api".to_owned()], 0), "{body}");
    // The row says the fit it matched on, and why.
    let row = &body["rows"][0];
    assert_eq!(row["flags"][0], "vocab=misfit", "{row}");
    assert_eq!(row["vocab"][0]["place"], "counted", "{row}");
    assert!(
        row.to_string()
            .contains("owned-by takes one per service; api has none")
    );
    assert_eq!(found(&w, "is:service fit:fits")?, ["web"]);
    Ok(())
}

#[test]
fn has_reads_a_key_as_required_does() -> TestResult {
    let w = owned()?;
    let typed = "required = [\"owner\"]\n\n[field.paged]\ntype = \"boolean\"\n";
    put_kind(&w, "service", typed)?;
    for (id, owner) in [
        ("empty", "[]"),
        ("object", "{\"team\": \"x\"}"),
        ("flag", "true"),
        ("blank", "\" \""),
        ("listed", "[\"x\"]"),
        ("named", "\"x\""),
        ("zero", "0"),
    ] {
        record(
            &w,
            id,
            "service",
            &format!(", \"owner\": {owner}, \"paged\": false"),
        )?;
        tie(&w, "owned-by", (id, "platform"), "explicit")?;
    }
    let absent = ["blank", "empty", "flag", "object"];
    assert_eq!(misfits(&w)?, absent);
    assert_eq!(found(&w, "is:service !has:owner")?, absent);
    let (body, exit) = find(&w, "is:service !has:owner", Some(Expect::None))?;
    assert_eq!(
        (body["trailer"]["expect"].as_str(), exit),
        (Some("violated"), 2)
    );
    assert_eq!(found(&w, "has:owner")?, ["listed", "named", "zero"]);
    // A field declares `paged` a boolean, so `false` is a value.
    assert_eq!(found(&w, "!has:paged")?, ["platform"]);
    Ok(())
}

/// A link written from another name of an asset is its link to both
/// readers, and one written from a name two assets answer to is neither a
/// match nor a miss for either (#343). Failed on v0.6.0-dev.58: `out:`
/// read the `from` as written while the count resolved it.
#[test]
fn a_link_from_another_name_is_the_assets_link() -> TestResult {
    let w = owned()?;
    let api = ", \"owner\": \"x\", \"aliases\": [\"api-svc\", \"shared\"]";
    record(&w, "api", "service", api)?;
    record(
        &w,
        "web",
        "service",
        ", \"owner\": \"x\", \"aliases\": [\"shared\"]",
    )?;
    tie(&w, "owned-by", ("api-svc", "platform"), "explicit")?;
    assert_eq!(misfits(&w)?, ["web"]);
    assert_eq!(found(&w, "out:owned-by")?, ["api"]);
    assert_eq!(found(&w, "in:owned-by=api")?, ["platform"]);
    let (body, exit) = find(&w, "is:service !out:owned-by", Some(Expect::None))?;
    assert_eq!((ids(&body), exit), (vec!["web".to_owned()], 2), "{body}");
    // `shared` names both services: web's count and `out:` are not told.
    tie(&w, "owned-by", ("shared", "platform"), "explicit")?;
    assert_eq!(misfits(&w)?, Vec::<String>::new());
    let (body, exit) = find(&w, "is:service !out:owned-by", Some(Expect::None))?;
    assert_eq!(ids(&body), Vec::<String>::new(), "{body}");
    assert_eq!(body["trailer"]["counts"]["undecided"], 1, "{body}");
    assert_eq!(
        (body["trailer"]["expect"].as_str(), exit),
        (Some("unknown"), 2)
    );
    let (body, _) = find(&w, "in:owned-by=web", None)?;
    assert_eq!(body["trailer"]["counts"]["undecided"], 1, "{body}");
    Ok(())
}

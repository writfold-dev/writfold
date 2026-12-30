//! `kb vocab check`, `find --where` and a plain `find` row read one typed
//! snapshot (#357): the seams the instance replay confirmed on
//! v0.6.0-dev.65 (`fixtures/instance-replay/reproducers/`), each failing on
//! that release. Seam 1 (#379): a link's `from` place reads the asset the
//! count reads. Seam 2 (#380): a query target that is another name of two
//! assets is a doubt. Seam 3 (#381): one coverage for both readers. Seam 4
//! (#382): a `find` row's flag is the counted fit. Seam 5 (#383): a word
//! that is not text is untyped and left over, never free or coerced.
mod support;

use serde_json::Value;
use support::vocab::{put, put_kind, put_relation};
use support::{TestResult, World, world};
use writfold_kb::verbs::find::Filter;
use writfold_kb::{Expect, Verb};

/// A KB with no records but the vocabulary each case adds.
fn empty() -> TestResult<World> {
    let w = world(&[])?;
    for dir in ["inventory/assets", "inventory/relationships"] {
        for entry in std::fs::read_dir(w.kb.join(dir))? {
            std::fs::remove_file(entry?.path())?;
        }
    }
    Ok(w)
}

fn asset(w: &World, id: &str, more: &str) -> TestResult {
    let text = format!("{{\"id\": \"{id}\", \"name\": \"{id}\"{more}}}\n");
    put(w, &format!("inventory/assets/{id}.json"), &text)
}

fn link(w: &World, file: &str, body: &str) -> TestResult {
    put(w, &format!("inventory/relationships/{file}.json"), body)
}

fn json(w: &World, verb: Verb) -> TestResult<(Value, u8)> {
    let mut request = w.request(verb);
    request.json = true;
    request.budget = writfold_kb::MAX_BUDGET;
    let out = writfold_kb::run(&request)?;
    Ok((serde_json::from_str(&out.text)?, out.exit))
}

/// `vocab check`: each listed record's fit, and the totals.
fn check(w: &World) -> TestResult<(Vec<(String, String)>, Value)> {
    let (body, _) = json(
        w,
        Verb::Vocab {
            check: true,
            rule: None,
        },
    )?;
    let rows = body["rows"].as_array().cloned().unwrap_or_default();
    let mut fits = Vec::new();
    for row in rows {
        let flags = row["flags"].as_array().cloned().unwrap_or_default();
        if let Some(flag) = flags
            .iter()
            .filter_map(Value::as_str)
            .find(|f| f.starts_with("vocab="))
        {
            fits.push((
                row["id"].as_str().unwrap_or_default().to_owned(),
                flag.to_owned(),
            ));
        }
    }
    Ok((fits, body["trailer"].clone()))
}

fn find(w: &World, expr: &str, want: Option<Expect>) -> TestResult<(Value, u8)> {
    json(
        w,
        Verb::FindWhere {
            expr: expr.into(),
            want,
        },
    )
}

fn ids(body: &Value) -> Vec<String> {
    let rows = body["rows"].as_array().cloned().unwrap_or_default();
    rows.iter()
        .map(|r| r["id"].as_str().unwrap_or_default().to_owned())
        .collect()
}

fn fit_of(fits: &[(String, String)], id: &str) -> Option<String> {
    fits.iter().find(|(i, _)| i == id).map(|(_, f)| f.clone())
}

#[test]
fn a_from_place_reads_the_asset_the_count_reads() -> TestResult {
    let w = empty()?;
    put_kind(&w, "svc", "")?;
    put_relation(&w, "run-by", "from = [\"job\", \"db\"]\n")?;
    asset(&w, "a2", ", \"kind\": \"svc\", \"aliases\": [\"a0\"]")?;
    link(
        &w,
        "run-by__a0__other-a0",
        "{\"type\": \"run-by\", \"from\": \"a0\", \"to\": \"other-a0\"}\n",
    )?;
    let (fits, _) = check(&w)?;
    // Read through a2, the asset its from names, the place is a misfit.
    assert_eq!(
        fit_of(&fits, "rel:run-by__a0__other-a0").as_deref(),
        Some("vocab=misfit"),
        "{fits:?}"
    );
    Ok(())
}

#[test]
fn a_target_of_two_assets_is_a_doubt() -> TestResult {
    let w = empty()?;
    asset(&w, "a0", ", \"aliases\": [\"both\"]")?;
    asset(&w, "a1", ", \"aliases\": [\"both\"]")?;
    link(
        &w,
        "depends-on__a0__a0",
        "{\"type\": \"depends-on\", \"from\": \"a0\", \"to\": \"a0\"}\n",
    )?;
    let (body, exit) = find(&w, "out:depends-on=both", Some(Expect::None))?;
    assert_eq!(ids(&body), Vec::<String>::new(), "{body}");
    assert_eq!(body["trailer"]["counts"]["undecided"], 1, "{body}");
    assert_eq!(
        (body["trailer"]["expect"].as_str(), exit),
        (Some("unknown"), 2)
    );
    Ok(())
}

#[test]
fn an_unread_asset_file_leaves_both_readers_undecided() -> TestResult {
    let w = empty()?;
    put_relation(&w, "needs", "each_from = \"some\"\n")?;
    asset(&w, "a5", "")?;
    // Under #1757 bounded doubt, an unreadable asset file cannot claim `a5`'s
    // path ID and is not a relationship file, so both readers agree `a5` lacks `needs`.
    put(&w, "inventory/assets/unparsed.json", "{ not json\n")?;
    let (fits, _trailer) = check(&w)?;
    assert_eq!(
        fit_of(&fits, "a5").as_deref(),
        Some("vocab=misfit"),
        "{fits:?}"
    );
    let (body, _) = find(&w, "!out:needs", None)?;
    assert_eq!(
        (ids(&body), &body["trailer"]["counts"]["undecided"]),
        (vec!["a5".into()], &Value::from(0))
    );
    // An unreadable canonical relationship file for `a5` leaves both readers undecided on `a5`.
    put(
        &w,
        "inventory/relationships/needs__a5__x.json",
        "{ not json\n",
    )?;
    let (fits, _trailer) = check(&w)?;
    assert_eq!(
        fit_of(&fits, "a5").as_deref(),
        Some("vocab=untyped"),
        "{fits:?}"
    );
    let (body, _) = find(&w, "!out:needs", None)?;
    assert_eq!(
        (ids(&body), &body["trailer"]["counts"]["undecided"]),
        (Vec::new(), &Value::from(1))
    );
    Ok(())
}

#[test]
fn a_word_that_is_not_text_is_untyped_and_left_over() -> TestResult {
    let w = empty()?;
    put_relation(&w, "run-by", "each_from = \"some\"\n")?;
    asset(&w, "a5", "")?;
    link(
        &w,
        "run-by__a5__true",
        "{\"type\": \"run-by\", \"from\": \"a5\", \"to\": true}\n",
    )?;
    let (fits, _) = check(&w)?;
    assert_eq!(
        fit_of(&fits, "rel:run-by__a5__true").as_deref(),
        Some("vocab=untyped"),
        "{fits:?}"
    );
    assert_eq!(
        fit_of(&fits, "a5").as_deref(),
        Some("vocab=untyped"),
        "{fits:?}"
    );
    let (body, exit) = find(&w, "!out:run-by", Some(Expect::None))?;
    assert_eq!(ids(&body), Vec::<String>::new(), "{body}");
    assert_eq!(
        (body["trailer"]["expect"].as_str(), exit),
        (Some("unknown"), 2)
    );
    // A kind that is not text is never read as a word: untyped, not a misfit.
    let w = empty()?;
    put_kind(&w, "team", "")?;
    asset(&w, "a2", ", \"kind\": [\"x\"]")?;
    asset(&w, "a3", ", \"kind\": 3")?;
    let (fits, _) = check(&w)?;
    assert_eq!(
        fit_of(&fits, "a2").as_deref(),
        Some("vocab=untyped"),
        "{fits:?}"
    );
    assert_eq!(
        fit_of(&fits, "a3").as_deref(),
        Some("vocab=untyped"),
        "{fits:?}"
    );
    Ok(())
}

#[test]
fn a_find_row_flags_the_fit_vocab_check_prints() -> TestResult {
    let w = empty()?;
    put_relation(&w, "needs", "each_from = \"one\"\n")?;
    asset(&w, "a4", "")?;
    let (fits, _) = check(&w)?;
    assert_eq!(
        fit_of(&fits, "a4").as_deref(),
        Some("vocab=misfit"),
        "{fits:?}"
    );
    let (body, _) = json(
        &w,
        Verb::Find {
            text: String::new(),
            filter: Filter {
                kinds: vec!["asset".into()],
                ..Filter::default()
            },
            signatures: false,
        },
    )?;
    let rows = body["rows"].as_array().cloned().unwrap_or_default();
    let row = rows.iter().find(|r| r["id"] == "a4").ok_or("a4 row")?;
    assert!(row["flags"].to_string().contains("vocab=misfit"), "{row}");
    Ok(())
}

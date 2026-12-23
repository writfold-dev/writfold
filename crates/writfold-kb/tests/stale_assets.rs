//! `kb stale` over assets whose `verified_at` or `ttl` cannot be read
//! (#942): each is said and counted, never dropped as fresh.
mod support;

use support::{TestResult, World, world};
use writfold_kb::Verb;

fn asset(w: &World, id: &str, keys: &str) -> TestResult {
    let dir = w.kb.join("inventory/assets");
    std::fs::create_dir_all(&dir)?;
    let text = format!(
        "{{\"id\": \"{id}\", \"type\": \"repo\", \"name\": \"{id}\", \"status\": \"active\"{keys}}}\n"
    );
    std::fs::write(dir.join(format!("{id}.json")), text)?;
    Ok(())
}

fn stale(w: &World, json: bool) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::Stale {
        scope: None,
        offline: true,
        cached: false,
    });
    request.json = json;
    request.budget = 1_000_000;
    w.run(&request)
}

/// The row of the asset `id`, when the answer has one.
fn row<'a>(text: &'a str, id: &str) -> Option<&'a str> {
    let start = format!("asset {id} ");
    text.lines().find(|line| line.starts_with(&start))
}

#[test]
fn a_date_or_a_lifetime_that_cannot_be_read_is_unverifiable_and_counted() -> TestResult {
    let w = world(&[])?;
    let old = "2026-01-01T00:00:00Z";
    asset(
        &w,
        "bad-date",
        ", \"verified_at\": \"last tuesday\", \"ttl\": \"30d\"",
    )?;
    let bad_ttl = format!(", \"verified_at\": \"{old}\", \"ttl\": \"ninety days\"");
    asset(&w, "bad-ttl", &bad_ttl)?;
    let (text, code) = stale(&w, false)?;
    assert_eq!(code, 2, "{text}");
    for (id, why) in [
        ("bad-date", "verified_at \"last tuesday\" is not a date"),
        ("bad-ttl", "ttl \"ninety days\" is not <N>d, <N>h or none"),
    ] {
        let line = row(&text, id).unwrap_or_default();
        assert!(
            line.contains(why) && line.ends_with("!unverifiable"),
            "{text}"
        );
    }
    assert!(text.contains(" unverifiable=2 "), "{text}");
    let (json, _) = stale(&w, true)?;
    let answer: serde_json::Value = serde_json::from_str(&json)?;
    assert_eq!(answer["trailer"]["counts"]["unverifiable"], 2, "{json}");
    let rows = answer["rows"].as_array().ok_or("rows")?;
    assert!(rows.iter().any(|row| row["id"] == "bad-ttl"), "{json}");
    // A read of the record carries the flag the stale row has.
    let (read, _) = w.run(&w.request(Verb::Context {
        target: "bad-date".into(),
        depth: 1,
    }))?;
    let line = row(&read, "bad-date").unwrap_or_default();
    assert!(line.ends_with("!unverifiable"), "{read}");
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Said {
    Nothing,
    Old,
    Recent,
    Never,
    Finite,
    Unreadable,
}

/// Every pair of values puts its asset in exactly one place, the expected
/// one: not judged, fresh, past its lifetime or unverifiable.
#[test]
fn every_pair_of_values_is_judged_and_none_is_dropped_as_fresh() -> TestResult {
    use Said::{Finite, Never, Nothing, Old, Recent, Unreadable};
    let dates = [
        (None, Nothing),
        (Some("null"), Nothing),
        (Some("\"  \""), Nothing),
        (Some("\"2026-01-01\""), Old),
        (Some("\"2026-01-01T00:00:00Z\""), Old),
        (Some("\"2999-01-01\""), Recent),
        (Some("\"last tuesday\""), Unreadable),
        (Some("\"2026-13-01\""), Unreadable),
        (Some("\"2026-01-01T00:00:00+02:00\""), Unreadable),
        (Some("20260101"), Unreadable),
        (Some("true"), Unreadable),
        (Some("[]"), Unreadable),
        (Some("{}"), Unreadable),
    ];
    let lifetimes = [
        (None, Never),
        (Some("null"), Never),
        (Some("\"\""), Never),
        (Some("\"none\""), Never),
        (Some("\"30d\""), Finite),
        (Some("\"1h\""), Finite),
        (Some("\"ninety days\""), Unreadable),
        (Some("\"30\""), Unreadable),
        (Some("\"d\""), Unreadable),
        (Some("\"-1d\""), Unreadable),
        (Some("\"99999999999999999999d\""), Unreadable),
        (Some("\"30é\""), Unreadable),
        (Some("30"), Unreadable),
        (Some("false"), Unreadable),
        (Some("{}"), Unreadable),
    ];
    let w = world(&[])?;
    let mut expected = Vec::new();
    for (d, (date, dated)) in dates.iter().enumerate() {
        for (t, (ttl, lived)) in lifetimes.iter().enumerate() {
            let id = format!("pair-{d}-{t}");
            let mut keys = String::new();
            for (key, value) in [("verified_at", date), ("ttl", ttl)] {
                if let Some(value) = value {
                    keys.push_str(&format!(", \"{key}\": {value}"));
                }
            }
            asset(&w, &id, &keys)?;
            let flag = match (dated, lived) {
                (Nothing, _) => None,
                (Unreadable, _) | (_, Unreadable) => Some("!unverifiable"),
                (Old, Finite) => Some("!past-ttl"),
                (_, _) => None,
            };
            expected.push((id, keys, flag));
        }
    }
    let (text, _) = stale(&w, false)?;
    for (id, keys, flag) in expected {
        let line = row(&text, &id);
        match flag {
            Some(flag) => assert!(
                line.is_some_and(|line| line.ends_with(flag)),
                "{id}{keys}: {line:?}"
            ),
            None => assert_eq!(line, None, "{id}{keys}"),
        }
    }
    Ok(())
}

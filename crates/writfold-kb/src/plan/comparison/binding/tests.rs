mod retention;

use super::{Boundary, Query, Source, read};
use crate::gate::receipt::{SCHEMA, canonical, parse, sha};
use serde_json::{Value, json};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use writfold_core::exits::{Delta, Observation, compare};

const PATH: &str = "runs/r/gates/fixed-one.json";
const OTHER: &str = "runs/r/gates/fixed-two.json";
type Test = Result<(), Box<dyn std::error::Error>>;

fn scratch(tag: &str, test: impl FnOnce(&Path) -> Test) -> Test {
    let root = std::env::temp_dir().join(format!("writfold-binding-{}-{tag}", std::process::id()));
    fs::create_dir(&root)?;
    fs::create_dir_all(root.join("runs/r/gates"))?;
    let result = test(&root);
    fs::remove_dir_all(root)?;
    result
}

fn query() -> Query {
    Query {
        run: "r".into(),
        gate: "fixed".into(),
        parent: "fix#1/loop".into(),
        round: 3,
    }
}

fn body() -> Value {
    json!({
        "schema": SCHEMA, "evaluator": "writfold test", "gate": "fixed", "class": "mechanical",
        "definition": {"digest": sha(b"checker"), "origin": "repo", "scope": ["src/**"]},
        "run": "r", "recorded": "then", "seq": 1,
        "subject": {"repo": "service", "repository_key": sha(b"repo"), "commit": "a".repeat(40),
                    "scope": sha(b"content"), "paths": 1, "dirty": 0},
        "command": {"argv": ["check"], "workdir": ".", "timeout_seconds": 30},
        "result": {"outcome": "fail", "exit_code": 1, "signal": null, "timed_out": false,
                   "subject_moved": false, "duration_ms": 5}
    })
}

fn file(root: &Path, path: &str, mut receipt: Value) -> std::io::Result<Boundary> {
    receipt["digest"] = json!(sha(canonical(&receipt).as_bytes()));
    fs::write(root.join(path), receipt.to_string())?;
    Ok(Boundary {
        round: 3,
        splice: Some("runs/r/plan/splice-fix.1~loop~try.3.json".into()),
        closure: vec![
            ("prep".into(), sha(b"nested")),
            ("try".into(), sha(b"body")),
        ],
        body: "try".into(),
        until: vec![
            json!({"gate": "fixed", "standing": "failed", "evidence": path,
            "witness": {"receipt": receipt["digest"], "repository_key": receipt["subject"]["repository_key"],
                        "definition": receipt["definition"]["digest"], "scope": receipt["definition"]["scope"],
                        "premises": []}}),
        ],
        reason: None,
    })
}

fn current(root: &Path, at: Boundary) -> (Source, Option<Observation>) {
    let [_, current] = read(root, &query(), [Boundary::default(), at]);
    current
}

#[test]
fn reuse_is_a_reference_and_each_exit_joins_its_own_order() -> Test {
    scratch("inputs", |root| {
        let mut receipt = body();
        let (a, b) = ("a".repeat(40), "b".repeat(40));
        receipt["premises"] =
            json!([{"record":"A","path":"a.md","blob":a}, {"record":"B","path":"b.md","blob":b}]);
        let mut prior = file(root, PATH, receipt.clone())?;
        prior.round = 2;
        prior.until[0]["witness"]["premises"] = json!(["B", "A"]);
        for (path, reused) in [(PATH, true), (OTHER, false)] {
            let mut next = file(root, path, receipt.clone())?;
            next.until[0]["witness"]["premises"] = json!(["A", "B"]);
            let [(left, prev), (right, now)] = read(root, &query(), [prior.clone(), next]);
            assert_eq!((left.reason, right.reason), (None, None));
            let delta = compare(prev.as_ref(), now.as_ref()).ok_or("unbound pair")?;
            assert_eq!((delta.reused, delta.inputs), (reused, Delta::Changed));
            let obs = prev.ok_or("missing prior")?;
            assert_eq!(
                obs.inputs,
                canonical(&json!([["B", b], ["A", a]])).as_bytes()
            );
            assert_eq!(obs.subject, sha(b"content").as_bytes());
            assert_eq!(obs.definition, sha(b"checker").as_bytes());
        }
        Ok(())
    })
}

#[test]
fn conflict_survives_an_unreadable_peer_but_a_legacy_citation_has_no_pin() -> Test {
    scratch("conflict", |root| {
        let mut prior = file(root, PATH, body())?;
        prior.round = 2;
        let mut peer = file(root, PATH, body())?;
        peer.until[0]["witness"]["receipt"] = json!(sha(b"replacement"));
        for reason in [None, Some("history-invalid")] {
            peer.reason = reason;
            let [(a, left), (b, right)] = read(root, &query(), [prior.clone(), peer.clone()]);
            assert!(a.reason.is_some() && left.is_none() && right.is_none());
            assert_eq!(b.reason, reason.or(Some("receipt-pin")));
            assert_eq!(b.pin, Some(sha(b"replacement")));
        }
        peer.reason = None;
        peer.until[0]
            .as_object_mut()
            .ok_or("item")?
            .remove("witness");
        let [(_, left), (b, right)] = read(root, &query(), [prior, peer]);
        assert_eq!(left.ok_or("missing prior")?.inputs, b"[]");
        assert_eq!(b.reason, Some("witness-missing"));
        assert!(right.is_none() && b.pin.is_none());
        Ok(())
    })
}

#[test]
fn no_alias_links_leaks_or_directory_fallback() -> Test {
    scratch("path", |root| {
        let mut at = file(root, PATH, body())?;
        let pin = at.until[0]["witness"]["receipt"].clone();
        for path in [
            "runs/r/gates/./fixed-one.json",
            "runs/r/gates//fixed-one.json",
            "runs/r/gates/../gates/fixed-one.json",
            "runs/x/gates/fixed-one.json",
            "/home/me/private",
            "https://secret@host",
            "runs/r/gates/https://secret@host",
        ] {
            at.until[0]["evidence"] = json!(path);
            let (source, obs) = current(root, at.clone());
            assert!(obs.is_none());
            assert_eq!(source.reason, Some("reference-invalid"));
            assert_eq!(source.pin.as_deref(), pin.as_str());
            assert_eq!(
                source.evidence.as_deref(),
                (!path.contains("secret") && !path.starts_with('/')).then_some(path)
            );
        }
        at.until[0]["evidence"] = json!(OTHER);
        let (source, obs) = current(root, at.clone());
        assert!(obs.is_none());
        assert_eq!(source.reason, Some("receipt-missing"));
        assert_eq!(source.pin.as_deref(), pin.as_str());
        symlink(root.join(PATH), root.join(OTHER))?;
        assert!(current(root, at).1.is_none());
        Ok(())
    })
}

#[test]
fn duplicate_keys_are_refused_without_changing_the_legacy_reader() -> Test {
    scratch("duplicates", |root| {
        let at = file(root, PATH, body())?;
        let raw = fs::read_to_string(root.join(PATH))?
            .replace(r#""repo":"#, r#""r\u0065po":"decoy","repo":"#);
        assert!(parse(&raw, "r", "fixed-one.json").is_ok());
        fs::write(root.join(PATH), raw)?;
        let (source, obs) = current(root, at);
        assert!(obs.is_none());
        assert_eq!(source.reason, Some("receipt-duplicate-key"));
        Ok(())
    })
}

#[test]
fn unsupported_filings_cannot_bind_even_with_matching_pins() -> Test {
    scratch("binding", |root| {
        for (key, value) in [
            ("class", json!("observed")),
            ("run", json!("another")),
            ("gate", json!("other")),
        ] {
            let mut receipt = body();
            receipt[key] = value;
            assert!(current(root, file(root, PATH, receipt)?).1.is_none());
        }
        for (field, key, value) in [
            ("subject", "record", json!({"id":"A","digest":sha(b"A")})),
            ("subject", "repository_key", json!("https://secret@host")),
            ("subject", "scope", json!("sha256:123")),
            ("definition", "scope", json!(["!repo:other/**"])),
            ("definition", "digest", json!("bad")),
        ] {
            let mut receipt = body();
            receipt[field][key] = value;
            assert!(current(root, file(root, PATH, receipt)?).1.is_none());
        }
        let at = file(root, PATH, body())?;
        for word in [
            "satisfied",
            "stale",
            "waived",
            "unknown",
            "failed, not accepted",
        ] {
            let mut changed = at.clone();
            changed.until[0]["standing"] = json!(word);
            assert!(current(root, changed).1.is_none());
        }
        Ok(())
    })
}

#[test]
fn retained_bytes_must_be_intact_at_this_filing() -> Test {
    scratch("retained", |root| {
        let mut receipt = body();
        receipt["retained"] = json!([{"name":"log", "bytes":3, "digest":sha(b"log")}]);
        receipt["result"]["evidence_missing"] = json!([]);
        let at = file(root, PATH, receipt)?;
        let dir = root.join("runs/r/evidence/fixed-one");
        fs::create_dir_all(&dir)?;
        assert_eq!(current(root, at.clone()).0.reason, Some("retained-invalid"));
        fs::write(dir.join("log"), b"bad")?;
        assert!(current(root, at.clone()).1.is_none());
        fs::write(dir.join("log"), b"log")?;
        assert!(current(root, at).1.is_some());
        Ok(())
    })
}

#[test]
fn duplicate_items_preserve_only_unambiguous_locators() -> Test {
    scratch("ambiguous", |root| {
        let mut at = file(root, PATH, body())?;
        at.until.push(at.until[0].clone());
        let (source, obs) = current(root, at.clone());
        assert!(source.pin.is_some() && obs.is_none());
        assert_eq!(source.reason, Some("until-ambiguous"));
        at.until[1]["witness"]["receipt"] = json!(sha(b"different"));
        let (source, obs) = current(root, at);
        assert_eq!(source.evidence.as_deref(), Some(PATH));
        assert!(source.pin.is_none() && obs.is_none());
        Ok(())
    })
}

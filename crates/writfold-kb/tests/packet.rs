//! `resume --packet` (#109): required rows first, cut to the budget by the
//! proved kernel; `packet=complete` only with every required row kept; a
//! required row that does not fit is `answer=unknown reason=budget`.
mod support;

use std::path::Path;
use support::{NOW, TestResult, World, world};
use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;

const RUN: &str = "run-20261101T090000Z-a1b2c3";

fn define(dir: &Path, id: &str, argv: &[&str]) -> TestResult {
    let gates = dir.join(".writfold/gates");
    std::fs::create_dir_all(&gates)?;
    let argv = serde_json::to_string(argv)?;
    let text = format!(
        "schema = \"writfold-gate/1\"\nid = \"{id}\"\nversion = 1\nclass = \"mechanical\"\nargv = {argv}\ntimeout_seconds = 60\nscope = [\"src/ledger.rs\"]\n"
    );
    std::fs::write(gates.join(format!("{id}.toml")), text)?;
    Ok(())
}

fn packet(w: &World, budget: usize) -> TestResult<(String, u8)> {
    let mut request = w.request(Verb::Packet {
        run: Some(RUN.into()),
    });
    request.cwd = w.code.clone();
    request.now = Some(NOW + 120);
    request.budget = budget;
    w.run(&request)
}

#[test]
fn whole_latest_checkpoint_or_an_explicit_omission() -> TestResult {
    let w = world(&[])?;
    let path = format!("runs/{RUN}/checkpoint.md");
    let mut request = w.request(Verb::Packet {
        run: Some(RUN.into()),
    });
    request.cwd = w.code.clone();
    let stop = "STOP: migrations are blocked";
    for n in [12, 13, 25] {
        let text = format!(
            "## before\nold note\n## latest\n\n{}{stop}\n",
            "item\n".repeat(n - 1)
        );
        std::fs::write(w.kb.join(&path), text)?;
        let (text, exit) = packet(&w, 8000)?;
        assert_eq!(exit, 0, "{text}");
        assert!(
            text.contains(&format!("{stop} @{path}:{}", n + 4)),
            "{text}"
        );
        assert!(!text.contains("old note"));
        assert!(trailer(&text).contains("packet=complete"));
        request.budget = 8000;
        request.json = true;
        let (json, exit) = w.run(&request)?;
        assert_eq!(exit, 0, "{json}");
        let answer: serde_json::Value = serde_json::from_str(&json)?;
        let rows = answer["rows"].as_array().ok_or("rows")?;
        let entry = rows
            .iter()
            .find(|r| r["kind"] == "checkpoint")
            .ok_or("checkpoint")?;
        let notes = entry["more"].as_array().ok_or("notes")?;
        assert_eq!(notes.len(), n);
        let last = notes.last().ok_or("last")?;
        assert_eq!(last["text"], stop);
        assert_eq!(last["path"], path);
        assert_eq!(last["line"], n + 4);
        assert_eq!(answer["trailer"]["packet"], "complete");
    }
    // A short prefix would fit, but the complete entry does not.
    request.budget = 400;
    let (json, exit) = w.run(&request)?;
    let answer: serde_json::Value = serde_json::from_str(&json)?;
    assert_eq!(exit, 2, "{json}");
    assert_eq!(answer["trailer"]["packet"], "partial");
    assert_eq!(answer["trailer"]["reason"], "budget");
    assert_eq!(answer["trailer"]["counts"]["required_omitted"], 1);
    assert!(json.contains(&format!("{path}:3")));
    assert!(!json.contains("\"text\":\"item\""));
    request.verb = Verb::Resume {
        run: Some(RUN.into()),
    };
    request.json = false;
    request.budget = 8000;
    assert!(w.run(&request)?.0.contains(stop));
    Ok(())
}

#[test]
fn unreadable_checkpoint_is_not_an_absent_optional_file() -> TestResult {
    let w = world(&[])?;
    let path = w.kb.join(format!("runs/{RUN}/checkpoint.md"));
    std::fs::write(&path, [0xff])?;
    let (text, exit) = packet(&w, 8000)?;
    assert_eq!(exit, 2, "{text}");
    assert!(text.contains("cannot read checkpoint"), "{text}");
    assert!(trailer(&text).contains("packet=partial"), "{text}");
    std::fs::remove_file(path)?;
    assert!(trailer(&packet(&w, 8000)?.0).contains("packet=complete"));
    Ok(())
}

fn gates(w: &World) -> TestResult {
    define(&w.kb, "ok", &["true"])?;
    define(&w.kb, "owed", &["false"])?;
    for id in ["ok", "owed"] {
        let mut request = w.request(Verb::Gate(GateVerb::Run {
            about: Vec::new(),
            id: id.into(),
            run: Some(RUN.into()),
            repo: Some(w.code.clone()),
            record: None,
            base: None,
        }));
        request.now = Some(NOW + 60);
        w.run(&request)?;
    }
    Ok(())
}

fn trailer(text: &str) -> &str {
    text.lines().last().unwrap_or_default()
}

#[test]
fn required_rows_come_first_and_a_roomy_packet_is_complete() -> TestResult {
    let w = world(&[])?;
    gates(&w)?;
    let (text, exit) = packet(&w, 4000)?;
    let t = trailer(&text);
    assert!(t.contains("packet=complete"), "{text}");
    assert!(
        t.contains("required_omitted=0 optional_omitted=0"),
        "{text}"
    );
    assert_ne!(exit, 2, "{text}");
    // The owed gate is required, so it comes before the satisfied one.
    let owed = text.find("gate owed [failed]").ok_or(text.clone())?;
    let ok = text.find("gate ok [satisfied]").ok_or(text.clone())?;
    assert!(owed < ok, "{text}");
    assert!(text.starts_with("run "), "{text}");
    Ok(())
}

#[test]
fn optional_rows_are_dropped_first_and_a_missing_required_row_is_unknown() -> TestResult {
    let w = world(&[])?;
    gates(&w)?;
    // The smallest budget that holds every row; one token less drops
    // only the last row, which is optional.
    let (mut lo, mut hi) = (1, 4000);
    while lo < hi {
        let mid = usize::midpoint(lo, hi);
        let (text, _) = packet(&w, mid)?;
        if trailer(&text).contains("optional_omitted=0 ")
            && !trailer(&text).contains("answer=unknown")
        {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    let tight = packet(&w, lo - 1)?;
    let (text, exit) = tight;
    assert!(trailer(&text).contains("packet=complete"), "{text}");
    assert!(!text.contains("gate ok [satisfied]"), "{text}");
    assert!(text.contains("gate owed [failed]"), "{text}");
    assert_ne!(exit, 2, "{text}");

    let (text, exit) = packet(&w, 5)?;
    let t = trailer(&text);
    assert!(t.contains("answer=unknown reason=budget"), "{text}");
    assert!(t.contains("packet=partial"), "{text}");
    assert!(
        text.contains(&format!("writfold kb resume {RUN}")),
        "{text}"
    );
    assert_eq!(exit, 2, "{text}");
    Ok(())
}

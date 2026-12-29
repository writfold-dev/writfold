use super::{Revision, parse};
use crate::gate::receipt::canonical;
use crate::write::atomic::digest;
use serde_json::json;

fn example() -> Revision {
    Revision {
        previous: None,
        parent: format!("sha256:{}", "b".repeat(64)),
        policy: 1,
        steps: vec!["change#1/check".into(), "change#1/finish".into()],
        reason: "Check the ‘broken’ case first".into(),
        by: "A & B".into(),
        recorded: "2026-12-15T10:00:00Z".into(),
        digest: String::new(),
        author: None,
    }
}

#[test]
fn the_digest_names_the_same_order_and_exact_filing() -> Result<(), String> {
    let original = example();
    let (name, raw) = original.encode("run")?;
    let text = std::str::from_utf8(&raw).map_err(|e| e.to_string())?;
    let parsed = parse(text, "run", &name)?;
    assert_eq!(parsed.body("run"), original.body("run"));
    assert_eq!(parsed.encode("run")?, (name.clone(), raw.clone()));
    assert!(parse(text, "another", &name).is_err());
    assert!(parse(text, "run", "revise.json").is_err());
    assert!(parse(&text.replace("A & B", "B & A"), "run", &name).is_err());
    assert!(parse(&text.replacen('{', "{\"by\":\"B\",", 1), "run", &name).is_err());
    Ok(())
}

#[test]
fn an_intact_digest_cannot_supply_missing_or_malformed_coordinates() -> Result<(), String> {
    for (key, value) in [
        ("steps", json!(["change#1/check", false])),
        ("reason", json!("first\nsecond")),
        ("by", json!("\u{1b}[31m")),
        ("recorded", json!("2026-02-31T00:00:00Z")),
        ("policy", json!(-1)),
        ("previous", json!("")),
        ("parent", json!(format!("sha256:{}", "A".repeat(64)))),
        ("skip", json!(true)),
        ("previous", json!(null)),
    ] {
        let mut body = example().body("run");
        if value.is_null() {
            body.as_object_mut().ok_or("object")?.remove(key);
        } else {
            body[key] = value;
        }
        let hex = digest(canonical(&body).as_bytes());
        body["digest"] = json!(format!("sha256:{hex}"));
        let name = format!("revise-{hex}.json");
        assert!(parse(&body.to_string(), "run", &name).is_err(), "{key}");
    }
    Ok(())
}

use super::{Baseline, Event, ROUTED, SCHEMA, Skip, bytes, bytes_at, epoch, name, parse};
use serde_json::json;

#[test]
fn genesis_bytes_stay_identical_and_the_new_digest_covers_the_route() -> Result<(), String> {
    let event = Event::Skip(Skip {
        node: "change#1/test".into(),
        reason: "skipped".into(),
        by: "owner".into(),
        saw: Vec::new(),
        records: Baseline::default(),
        recorded: "2026-11-12T00:00:00Z".into(),
        author: None,
    });
    let genesis = bytes("run-1", &event);
    assert_eq!(
        crate::write::atomic::digest(&genesis),
        "9452ae872ceece664f8ddcfe69961ba8fe0adc148f721e0caf7111fc9cec1cd7"
    );
    let genesis = String::from_utf8(genesis).map_err(|e| e.to_string())?;
    assert_eq!(epoch(&genesis)?, None);
    let tip = format!("sha256:{}", "a".repeat(64));
    let routed =
        String::from_utf8(bytes_at("run-1", &event, Some(&tip))).map_err(|e| e.to_string())?;
    assert_eq!(epoch(&routed)?.as_deref(), Some(tip.as_str()));
    let file = name(&event);
    assert!(matches!(parse(&routed, "run-1", &file)?, Event::Skip(_)));
    let edited = routed.replace(&tip, &format!("sha256:{}", "b".repeat(64)));
    assert!(epoch(&edited).is_ok());
    assert!(parse(&edited, "run-1", &file).is_err());
    for raw in [genesis, routed] {
        // Last-key-wins JSON would still have the right digest.
        let duplicate = raw.replace("\"entries\":", "\"entr\\u0069es\": 1, \"entries\":");
        assert!(epoch(&duplicate).is_err());
        assert!(parse(&duplicate, "run-1", &file).is_err());
    }
    Ok(())
}

#[test]
fn only_routed_events_name_exactly_one_canonical_digest() {
    let hex = "a".repeat(64);
    for bad in [
        json!({"schema": SCHEMA, "route": null}),
        json!({"schema": SCHEMA, "route": format!("sha256:{hex}")}),
        json!({"schema": ROUTED}),
        json!({"schema": ROUTED, "route": null}),
        json!({"schema": ROUTED, "route": hex}),
        json!({"schema": ROUTED, "route": "sha256:abc"}),
        json!({"schema": ROUTED, "route": format!("sha256:{hex}a")}),
        json!({"schema": ROUTED, "route": format!("sha256:{}", hex.to_uppercase())}),
    ] {
        assert!(epoch(&bad.to_string()).is_err(), "{bad}");
    }
}

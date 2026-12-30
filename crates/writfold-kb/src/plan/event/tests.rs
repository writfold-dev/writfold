use super::{Baseline, Done, Event, Include, Met, Splice, bytes, name, parse};

#[test]
fn events_round_trip_and_edits_are_invalid() -> Result<(), String> {
    let splice = Event::Splice(Splice {
        parent: String::new(),
        template: "change".into(),
        digest: "sha256:aa".into(),
        ordinal: 1,
        again: false,
        source: ".writfold/plans/change.toml".into(),
        includes: Vec::new(),
        until: Vec::new(),
        saw: Vec::new(),
        records: Baseline::default(),
        recorded: "2026-11-12T00:00:00Z".into(),
    });
    assert_eq!(name(&splice), "splice-change.1.json");
    let text = String::from_utf8(bytes("run-1", &splice)).map_err(|e| e.to_string())?;
    assert!(!text.contains("includes"), "no includes, no key: {text}");
    assert!(!text.contains("again"), "no repeat, no key: {text}");
    let mut nested = match &splice {
        Event::Splice(s) => s.clone(),
        _ => return Err("a splice".into()),
    };
    nested.parent = "change#1/review".into();
    nested.ordinal = 2;
    nested.again = true;
    nested.includes = vec![Include {
        name: "read".into(),
        digest: "sha256:bb".into(),
        source: ".writfold/plans/read.toml".into(),
    }];
    let nested = Event::Splice(nested);
    assert_eq!(name(&nested), "splice-change.1~review~change.2.json");
    let back = String::from_utf8(bytes("run-1", &nested)).map_err(|e| e.to_string())?;
    assert!(
        matches!(parse(&back, "run-1", &name(&nested))?, Event::Splice(s) if s.includes.len() == 1 && s.again && s.parent == "change#1/review")
    );
    assert!(
        matches!(parse(&text, "run-1", "splice-change.1.json")?, Event::Splice(s) if s.template == "change")
    );
    assert!(parse(&text, "run-2", "splice-change.1.json").is_err());
    assert!(parse(&text, "run-1", "splice-other.1.json").is_err());
    assert!(
        parse(
            &text.replace("change", "chance"),
            "run-1",
            "splice-chance.1.json"
        )
        .is_err()
    );
    let done = Event::Done(Done {
        node: "change#1/implement".into(),
        met: vec![Met {
            gate: "unit".into(),
            standing: "satisfied".into(),
            evidence: Some("runs/run-1/gates/unit-x.json".into()),
            definition: "sha256:11".into(),
            content: "sha256:22".into(),
        }],
        premises: Vec::new(),
        saw: Vec::new(),
        records: Baseline::default(),
        recorded: "2026-11-12T00:00:00Z".into(),
    });
    assert_eq!(name(&done), "done-change.1~implement.json");
    let text = String::from_utf8(bytes("run-1", &done)).map_err(|e| e.to_string())?;
    assert!(matches!(parse(&text, "run-1", &name(&done))?, Event::Done(d) if d.met.len() == 1));
    Ok(())
}

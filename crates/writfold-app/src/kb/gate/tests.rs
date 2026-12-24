use writfold_kb::Verb;
use writfold_kb::gate::GateVerb;
use writfold_kb::gate::checklist::Rows;

fn verb(args: &str) -> Result<Verb, String> {
    let args: Vec<String> = args.split(' ').map(str::to_owned).collect();
    super::super::args::verb_of(&args)
}

#[test]
fn gate_verbs() -> Result<(), String> {
    let run = verb("gate run unit --repo . --run r1")?;
    assert!(matches!(
        run,
        Verb::Gate(GateVerb::Run { ref id, run: Some(ref r), repo: Some(_), record: None, .. }) if id == "unit" && r == "r1"
    ));
    assert!(matches!(
        verb("gate run decommission --record harbor-api")?,
        Verb::Gate(GateVerb::Run { ref id, record: Some(ref r), .. }) if id == "decommission" && r == "harbor-api"
    ));
    assert!(verb("gate status --record x").is_err());
    assert!(matches!(
        verb("gate status")?,
        Verb::Gate(GateVerb::Status {
            run: None,
            repo: None,
            ..
        })
    ));
    assert!(matches!(
        verb("gate lines --run r")?,
        Verb::Gate(GateVerb::Lines { .. })
    ));
    assert!(matches!(
        verb("gate verify runs/r/gates/unit-x.json")?,
        Verb::Gate(GateVerb::Verify { .. })
    ));
    assert!(matches!(
        verb("gate waive unit --reason flaky --by me")?,
        Verb::Gate(GateVerb::Say(ref s)) if s.id == "unit" && s.text == "flaky"
    ));
    assert!(matches!(
        verb("gate attest review --statement read --by me --run r")?,
        Verb::Gate(GateVerb::Say(_))
    ));
    assert!(matches!(
        verb("gate cover review errors supported gate:unit runs/r/gates/unit-x.json --by me --note n")?,
        Verb::Gate(GateVerb::Cover(ref c)) if c.references.len() == 2 && c.note.as_deref() == Some("n")
    ));
    assert!(matches!(
        verb("gate cover review perf not-applicable --reason none --by me")?,
        Verb::Gate(GateVerb::Cover(ref c)) if c.references.is_empty() && c.reason.as_deref() == Some("none")
    ));
    assert!(matches!(
        verb("gate cover review --from rows.jsonl --by me --run r")?,
        Verb::Gate(GateVerb::CoverBatch(ref b)) if b.from == Rows::File("rows.jsonl".into()) && b.run.as_deref() == Some("r")
    ));
    assert!(matches!(
        verb("gate cover review --from - --by me")?,
        Verb::Gate(GateVerb::CoverBatch(ref b)) if b.from == Rows::Stdin && b.gate == "review"
    ));
    assert!(matches!(
        verb("gate run review --about pr=org/repo#12 --about brief=notes/brief.md")?,
        Verb::Gate(GateVerb::Run { ref about, .. }) if about == &["pr=org/repo#12", "brief=notes/brief.md"]
    ));
    assert!(matches!(
        verb("gate withdraw review --about pr=1 --reason mistyped --by me")?,
        Verb::Gate(GateVerb::Say(ref s)) if s.about == ["pr=1"] && s.text == "mistyped"
    ));
    Ok(())
}

#[test]
fn what_no_gate_verb_takes() {
    for bad in [
        "gate cover review --from -",
        "gate cover review errors --from - --by me",
        "gate cover review --from - --by me --reason x",
        "gate cover review --from - --by me --note x",
        "gate cover review --from - --by me --statement x",
        "gate status --from x",
        "gate attest review --reason x --by me",
        "gate waive unit --reason x",
        "gate status --by me",
        "gate",
        "gate run",
        "gate run a b",
        "gate status x",
        "gate verify x --run r",
        "gate status --note x",
        "gate waive unit --reason x --by me --note y",
        "gate cover review errors supported gate:unit",
        "gate cover review errors met gate:unit --by me",
        "gate cover review errors",
        "gate sing",
        "gate attest review --statement x --by me --about pr=1",
        "gate withdraw review --about pr=1 --by me",
        "gate withdraw review --about pr=1 --reason x",
        "gate set-aside f --reason x --by me --about pr=1",
    ] {
        assert!(verb(bad).is_err(), "{bad}");
    }
}

//! The intent line names what a mode held without asking (#1297).
use super::*;

#[test]
fn an_intent_names_the_mode_that_held_it_and_an_older_line_reads_as_before() -> TestResult {
    let call = Call {
        net: false,
        shows: Vec::new(),
        commit: None,
        id: CallId(4),
        agent: AgentId(2),
        tool: "edit".into(),
        kind: Kind::Write,
        subject: "src/main.rs".into(),
        args: String::new(),
    };
    let none = writfold_harness::tool::Allowed::host(Vec::new());
    let mut held = none.clone();
    held.unasked = vec![(Mode::Flow, "change"), (Mode::Flow, "network")];
    let older = codec::intent(&call, &none);
    let newer = codec::intent(&call, &held);
    assert_eq!(older["intent"].get("held_by"), None);
    assert_eq!(newer["intent"]["held_by"], "flow");
    assert_eq!(
        newer["intent"]["held"],
        serde_json::json!(["change", "network"])
    );
    let (_dir, at) = scratch("held-by")?;
    std::fs::write(&at, format!("{older}\n{newer}\n")).map_err(|why| why.to_string())?;
    let read = read(&at)?.ok_or("no journal")?;
    let one = (CallId(4), "edit".into(), "src/main.rs".into());
    assert_eq!(read.intents, [one.clone(), one]);
    Ok(())
}

//! `read agent:<id>`: a child's transcript (#527).
use super::*;
use writfold_harness::tool::Allowed;

#[test]
fn a_childs_transcript_reads_from_the_journal_with_its_own_receipt() -> Result<(), String> {
    use crate::journal::FileJournal;
    use writfold_harness::{
        event::Event,
        id::AgentId,
        port::Journal,
        tool::{Call, Kind},
    };
    let (_guard, tree) = dir("transcript")?;
    let retained = Retained::in_git_dir(&tree.join("git"), "s");
    let at = retained.journal.clone().ok_or("no journal path")?;
    let mut journal = FileJournal::open(&at).map_err(|why| why.to_string())?.0;
    for (agent, text) in [(1, "check the default\n"), (2, "someone else\n")] {
        journal.applied(&Event::Prompt {
            agent: AgentId(agent),
            text: text.into(),
        })?;
    }
    journal.intent(
        &Call {
            net: false,
            shows: Vec::new(),
            commit: None,
            id: CallId(5),
            agent: AgentId(1),
            tool: "read".into(),
            kind: Kind::Read,
            subject: "src/config.rs".into(),
            args: String::new(),
        },
        &Allowed::none(),
    )?;
    let read = Read {
        work: Default::default(),
        tree: tree.clone(),
        trees: Default::default(),
        seen: crate::seen::Seen::default(),
        retained,
        pins: Pins::default(),
    };
    let out = read.run(&call("agent:1", "L2-L2"), &Allowed::none(), &mut |_| {});
    assert_eq!(out.status, Status::Ok, "{}", out.text);
    assert_eq!(out.text, "ran: #5 read src/config.rs\n");
    assert_eq!(out.receipt.source.as_deref(), Some("agent:1#L2-L2"));
    // A range never claims the whole; no range does.
    assert_eq!(out.receipt.coverage, Coverage::Partial { left: 1 });
    let whole = read.run(&call("agent:1", ""), &Allowed::none(), &mut |_| {});
    assert_eq!(whole.receipt.coverage, Coverage::Whole);
    assert_eq!(
        whole.text,
        "prompt: check the default\nran: #5 read src/config.rs\n"
    );
    let none = read.run(&call("agent:9", ""), &Allowed::none(), &mut |_| {});
    assert_eq!(none.status, Status::Error);
    assert!(
        none.text.contains("holds nothing of agent:9"),
        "{}",
        none.text
    );
    Ok(())
}

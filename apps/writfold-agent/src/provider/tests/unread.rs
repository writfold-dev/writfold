//! Arguments that do not read refuse their own call (#1836).
use crate::provider::history::History;
use crate::provider::tools::{decode, unread};
use writfold_harness::{
    event::{Named, Recorded, Wanted},
    id::AgentId,
    port::{ModelStep, Past},
    tool::Kind,
};

#[test]
fn every_way_arguments_fail_to_read_names_the_argument_and_what_the_tool_takes() {
    for (name, arguments, says) in [
        ("kb", r#"{"line":"show","model":"x"}"#, "\"model\""),
        ("read", r#"{"path":"a","path":"b"}"#, "given twice"),
        ("read", r#"{"range":"L1-L2"}"#, "\"path\""),
        ("read", r#"{"path":7}"#, "\"path\""),
        ("read", r#"["a.rs"]"#, "not an object"),
        ("read", "a.rs", "not JSON"),
    ] {
        let why = decode(name, arguments).err().unwrap_or_default();
        let step = unread(name, arguments, &why);
        let Some(ModelStep::Unread {
            tool, args, why, ..
        }) = step
        else {
            unreachable!("{name} {arguments}: not refused alone");
        };
        assert_eq!((tool.as_str(), args.as_str()), (name, arguments));
        assert!(why.contains(says), "{why}");
        assert!(why.contains(&format!("; next: {name} takes ")), "{why}");
    }
    assert_eq!(unread("nothing", "{}", "why"), None);
}

#[test]
fn an_edit_key_may_recur_in_another_replacement_but_not_in_the_same_one() {
    let good = r#"{"path":"a","edits":[{"before":"a","after":"b"},{"before":"b","after":"c"}]}"#;
    assert!(decode("edit", good).is_ok());
    for after in ["after", r#"\u0061fter"#] {
        let bad = good.replace(r#""after":"c""#, &format!(r#""after":"c","{after}":"d""#));
        assert_eq!(
            decode("edit", &bad),
            Err("edit: argument \"after\" is given twice".to_owned())
        );
    }
}

/// On a resume an unread call is shown as it came; a call that reads is
/// encoded from what it named, whatever that name is.
#[test]
fn a_resume_tells_an_unread_call_from_a_call_by_its_record_not_its_words() {
    let call = |unread, subject: &str, args: &str| {
        let named = Named {
            tool: "read".into(),
            kind: Kind::Read,
            subject: subject.into(),
            args: args.into(),
        };
        let recorded = Recorded {
            unread,
            ..Recorded::default()
        };
        Wanted::recorded(named, recorded)
    };
    let calls = [
        call(false, "(unread)", ""),
        call(true, "", r#"{"paht":"a"}"#),
    ];
    let mut history = History::default();
    let past = Past::Said {
        text: "",
        calls: &calls,
        items: None,
    };
    history.recall(AgentId::MAIN, past);
    let sent: Vec<String> = (history.wire(AgentId::MAIN).iter())
        .filter_map(|item| item["arguments"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(sent, [r#"{"path":"(unread)"}"#, r#"{"paht":"a"}"#]);
}

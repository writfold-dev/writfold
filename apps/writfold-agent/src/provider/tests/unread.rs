//! Arguments that do not read refuse their own call (#1836).
use crate::provider::tools::{decode, unread};
use writfold_harness::port::ModelStep;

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

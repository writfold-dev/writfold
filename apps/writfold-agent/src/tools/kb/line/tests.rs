//! What each line is to the tool (#1713), and whose a statement is (#1714).
use super::{Line, Unread, judged, read};
use crate::tools::kb::author::Names;
use crate::tools::kb::reads::act;
use std::path::PathBuf;
use writfold_harness::wants::Act;
use writfold_kb::Author;

fn words(line: &str) -> Vec<String> {
    crate::tools::kb::words(line).unwrap_or_default()
}

fn why(line: &str) -> String {
    match read(&words(line), PathBuf::from("/"), "model:m") {
        Err(Unread::Not(why)) => why,
        Err(Unread::Help(_)) => "help".into(),
        Ok(_) => String::new(),
    }
}

/// Who a line's statement is by, as the request Core gets says.
fn by(line: &str) -> Option<String> {
    let Ok(Line::Core { mut request, .. }) = read(&words(line), PathBuf::from("/"), "model:m")
    else {
        return None;
    };
    match request.verb.author()? {
        Author::Required(by) => Some(by.clone()),
        Author::Optional(by) => by.clone(),
    }
}

/// Every verb that keeps who did it, without `--by`.
const SIGNED: [&str; 12] = [
    "gate attest review --statement s",
    "gate waive unit --reason r",
    "gate cover review errors unsupported --reason r",
    "gate cover review --from rows.jsonl",
    "gate set-aside f.json --reason r",
    "plan skip --reason r",
    "plan repin --reason r",
    "plan revise --run r --parent h --step a --step b --reason r",
    "status HBR-7 --set done",
    "deliver attest --check c --statement s",
    "deliver waive --check c --reason r",
    "deliver withdraw --reason r",
];

#[test]
fn the_host_writes_who_did_it_and_takes_no_other_name() {
    for line in SIGNED.into_iter().chain(["deliver posted --ref r"]) {
        assert_eq!(
            by(line).as_deref(),
            Some("model:m"),
            "{line}: {}",
            why(line)
        );
        let same = format!("{line} --by model:m");
        assert_eq!(by(&same).as_deref(), Some("model:m"), "{same}");
        for named in [
            format!("{line} --by operator"),
            format!("{line} --by=model:x"),
        ] {
            assert!(
                why(&named).contains("recorded as by model:m"),
                "{named}: {}",
                why(&named)
            );
        }
    }
    // A wrong line still answers with what is wrong with it.
    assert!(why("gate attest review").contains("--statement"));
    assert!(why("find x --by operator").contains("--by"));
}

#[test]
fn each_verb_is_judged_by_what_it_does() {
    for (lines, grant) in [
        (
            &[
                "brief",
                "find x",
                "vocab",
                "vocab check",
                "vocab next A",
                "policy",
                "policy --use",
                "flow show",
                "agent inspect reviewer",
                "guard status",
                "checker list",
                "index status",
                "proposals list",
                "proposals show p1",
                "deliver modes",
                "deliver status",
                "deliver match --from f",
                "deliver payload",
                "cite make repo src/a.rs 1-2",
            ][..],
            Act::Kb,
        ),
        (
            &[
                "checkpoint --note n",
                "record ticket AB-1 --title t",
                "observe --source github --locator x --status ok",
                "propose ticket AB-1 --title t --assets a",
                "deliver prepare --mode pr-comment --from f",
                "deliver attest --check c --statement s",
                "status HBR-7 --set done",
            ],
            Act::Plan,
        ),
        (&["gate status", "gate waive unit --reason r"], Act::Gate),
        (&["plan status", "plan skip --reason r"], Act::Plan),
    ] {
        for line in lines {
            assert!(why(line).is_empty(), "{line}: {}", why(line));
            assert_eq!(act(line), grant, "{line}");
        }
    }
}

#[test]
fn a_withheld_line_says_why_and_the_next_step() {
    for line in [
        "hook session-start",
        "guard check",
        "guard record",
        "guard selftest",
        "guard log",
        "init",
        "index rebuild",
        "index verify",
        "index check",
        "export",
        "handoff receive --protected r --old a --candidate b",
        "handoff check --policy a --candidate b",
        "agent prepare p --input f --out d",
        "reports list",
        "proposals accept p1",
        "proposals drop p1",
        "deliver check",
        "deliver payload --to out.txt",
        "catalog diff c",
        "repos",
        "find --eval",
        "impact A --manifest m.json",
        "propose ticket AB-1 --title t --assets a --tracked",
        "plan set --from -",
        "gate cover review --from -",
        "deliver prepare --mode m --from -",
    ] {
        let said = why(line);
        assert!(
            said.contains("not offered to the kb tool"),
            "{line}: {said}"
        );
        assert!(said.contains("; next: "), "{line}: {said}");
    }
    assert_eq!(
        why("init"),
        "kb init: not offered to the kb tool: it sets up or rebuilds what the session stands on; next: the operator runs `writfold kb init` in a shell"
    );
}

#[test]
fn a_line_s_files_are_those_it_names() {
    let named = |line: &str| match judged(&words(line), PathBuf::from("/t")) {
        Ok(Line::Core { request, .. }) => format!("{:?}", request.verb.offer().named),
        Ok(Line::Flow { check, .. }) => format!("{check:?}"),
        Err(_) => "refused".into(),
    };
    for (line, file) in [
        ("deliver prepare --mode m --from a.md", "\"a.md\""),
        ("deliver match --from a.md", "\"a.md\""),
        (
            "deliver prepare --mode m --part title=t.txt --part body=b.md",
            "\"b.md\"",
        ),
        ("plan set --from p.toml", "\"p.toml\""),
        (
            "gate cover review --from rows.jsonl --by model",
            "\"rows.jsonl\"",
        ),
        (
            "observe --source s --locator l --status ok --snapshot s.txt",
            "\"s.txt\"",
        ),
        ("lint a.toml", "\"a.toml\""),
        ("flow show --check docs/f.md", "\"/t/docs/f.md\""),
        ("cite make repo src/a.rs 1-2", "path: \"src/a.rs\""),
    ] {
        assert!(named(line).contains(file), "{line}: {}", named(line));
    }
}

#[test]
fn a_child_s_statement_names_the_child() {
    use writfold_harness::id::{AgentId, CallId};
    let names = Names::default();
    names.declare(["reviewer".to_owned()]);
    names.started(AgentId(1), "reviewer");
    // A name the spawning model made up is not recorded.
    names.started(AgentId(3), "operator");
    let call = |agent, args: &str| writfold_harness::tool::Call {
        id: CallId(1),
        agent,
        tool: "kb".into(),
        kind: writfold_harness::tool::Kind::Kb,
        subject: String::new(),
        args: args.into(),
        net: false,
        shows: Vec::new(),
        commit: None,
    };
    let signed = r#"{"model":"openai/gpt"}"#;
    assert_eq!(
        names.author(&call(AgentId::MAIN, signed)),
        "model:openai/gpt"
    );
    assert_eq!(
        names.author(&call(AgentId(1), signed)),
        "model:openai/gpt agent:reviewer"
    );
    assert_eq!(
        names.author(&call(AgentId(2), "")),
        "model:unknown agent:agent-2"
    );
    assert_eq!(
        names.author(&call(AgentId(3), signed)),
        "model:openai/gpt agent:agent-3"
    );
}

/// The guide's section names every verb the tool offers.
#[test]
fn the_guide_lists_what_is_offered() -> Result<(), String> {
    let guide = include_str!("../../../../../../docs/guide/harness.md");
    let section = (guide.split_once("## The `kb` tool"))
        .and_then(|(_, rest)| rest.split_once("\n## "))
        .ok_or("no section")?
        .0;
    for verb in [
        "find",
        "vocab check",
        "policy",
        "guard status",
        "checker list",
        "index status",
        "proposals show",
        "deliver payload",
        "record investigation",
        "cite make",
        "observe",
        "propose",
        "flow show",
        "status --set",
        "gate set-aside",
        "plan repin",
        "deliver posted",
    ] {
        assert!(section.contains(&format!("`{verb}")), "{verb}");
    }
    Ok(())
}

/// `--by` on a line that records nobody is refused, not passed over (#1714).
#[test]
fn by_is_refused_where_it_records_nobody() {
    for line in ["gate run unit --by operator", "brief --by=operator"] {
        let words = crate::tools::kb::words(line).unwrap_or_default();
        let read = crate::tools::kb::line::read(&words, "/".into(), "model:t");
        assert!(read.is_err(), "{line}");
    }
}

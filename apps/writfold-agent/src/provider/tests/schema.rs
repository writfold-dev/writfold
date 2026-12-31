//! The declared schemas and the readers agree, for every tool (#526): what
//! the model is told it may send is exactly what `decode` accepts, and what
//! `decode` hands the engine is what the engine's own parsers read.
use crate::provider::tools::{declared, decode, definitions};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use writfold_harness::engine::spawn_args::options;
use writfold_harness::tool::Kind;

/// Calls that are valid, together using every argument each tool declares.
fn examples() -> Vec<(&'static str, Value)> {
    vec![
        (
            "read",
            json!({"path": "a.rs", "range": "L1-L9", "plain": false}),
        ),
        (
            "search",
            json!({"pattern": "x", "path": "src", "glob": "*.rs", "limit": 5, "offset": 1, "regex": true}),
        ),
        ("search", json!({"paths": "src/*"})),
        (
            "compose",
            json!({"script": "read('a.rs')", "looks": 10, "why": "inspect"}),
        ),
        ("edit", json!({"path": "a.rs", "before": "a", "after": "b"})),
        (
            "edit",
            json!({"path": "a.rs", "edits": [{"before": "a", "after": "b"}]}),
        ),
        ("edit", json!({"path": "b.rs", "create": "text"})),
        ("edit", json!({"path": "b.rs", "write": "whole text"})),
        ("edit", json!({"path": "b.rs", "delete": true})),
        ("edit", json!({"path": "a.rs", "move": "c.rs"})),
        ("edit", json!({"undo": 1})),
        (
            "edit",
            json!({"changes": [{"path": "a.rs", "before": "a", "after": "b"}, {"path": "c.rs", "create": "new"}]}),
        ),
        (
            "run",
            json!({"command": "ls", "write": ["/tmp"], "read": ["/etc"], "network": true,
                   "outside": false, "why": "needed", "timeout_s": 5}),
        ),
        ("web", json!({"url": "https://example.org/page"})),
        ("kb", json!({"line": "find x"})),
        ("skill", json!({"id": "notes"})),
        ("deliver", json!({"candidate": "c-1"})),
        ("publish", json!({"candidate": "c-1", "route": "mail send"})),
        (
            "commit",
            json!({"message": "Say two", "paths": ["a.rs"], "branch": "fix/two"}),
        ),
        (
            "worktree",
            json!({"repository": "/r/docs", "branch": "topic", "base": "main",
                   "path": "../docs-topic"}),
        ),
        (
            "worktree",
            json!({"repository": "/r/docs", "path": "../docs-topic", "remove": true}),
        ),
        (
            "push",
            json!({"branch": "topic", "remote": "origin", "repository": "/r/docs"}),
        ),
        ("forward", json!({"to": "main", "repository": "/r/docs"})),
        (
            "merge",
            json!({"how": "forward", "to": "main", "repository": "/r/docs"}),
        ),
        (
            "merge",
            json!({"how": "merge", "from": "topic", "message": "Merge topic"}),
        ),
        ("merge", json!({"from": "change:7"})),
        (
            "ask",
            json!({"question": "Which?", "many": false, "typed": true,
                   "options": [{"label": "a", "says": "first"}, {"label": "b", "says": "second"}]}),
        ),
    ]
    .into_iter()
    .chain(fleet_examples())
    .collect()
}

fn fleet_examples() -> Vec<(&'static str, Value)> {
    vec![
        (
            "spawn",
            json!({"profile": "reviewer", "prompt": "review it", "tree": "own", "askable": ["network"]}),
        ),
        (
            "spawn",
            json!({"name": "reader", "prompt": "look", "model": "small", "effort": "low", "requests": 40, "background": true, "seconds": 30, "bound": true, "tools": ["read", "edit"], "max_calls": 10, "step": "implement"}),
        ),
        ("mail", json!({"to": "main/reviewer", "text": "hello"})),
        (
            "mail",
            json!({"to": "main/reviewer", "text": "continue", "requests": 5}),
        ),
        ("adopt", json!({"agent": "main/reviewer"})),
        ("wait", json!({"handles": ["main/reviewer"], "seconds": 10})),
        ("stop", json!({"agent": "main/reviewer"})),
        ("hand_over", json!({"agent": "main/reviewer"})),
        (
            "report",
            json!({"about": "search", "kind": "bug", "title": "t", "expected": "e", "got": "g",
                   "repro": "r"}),
        ),
    ]
}

fn names(def: &Value, key: &str) -> BTreeSet<String> {
    match &def["parameters"][key] {
        Value::Object(map) => map.keys().cloned().collect(),
        Value::Array(list) => list
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => BTreeSet::new(),
    }
}

#[test]
fn every_declared_tool_has_examples_and_every_example_a_declared_tool() {
    let declared_names: BTreeSet<String> = definitions()
        .iter()
        .filter_map(|def| def["name"].as_str().map(str::to_owned))
        .collect();
    let exampled: BTreeSet<String> = examples().iter().map(|(n, _)| (*n).to_owned()).collect();
    assert_eq!(declared_names, exampled);
}

#[test]
fn write_kind_tools_are_only_edit_and_adopt_1584() {
    let mut write_tools: BTreeSet<String> = BTreeSet::new();
    for (tool, args) in examples() {
        if let Ok(decoded) = decode(tool, &args.to_string())
            && decoded.kind == Kind::Write
        {
            write_tools.insert(decoded.tool.to_owned());
        }
    }
    let write_tools: Vec<String> = write_tools.into_iter().collect();
    assert_eq!(
        write_tools,
        vec!["adopt".to_owned(), "edit".to_owned()],
        "a new Kind::Write tool requires revisiting #1584's splice-only view guarantee"
    );
}

#[test]
fn what_a_schema_declares_is_what_decode_accepts() {
    for def in definitions() {
        let name = def["name"].as_str().unwrap_or_default();
        let properties = names(&def, "properties");
        let required = names(&def, "required");
        assert!(
            required.is_subset(&properties),
            "{name}: required not declared"
        );
        assert_eq!(
            declared(name).into_iter().collect::<BTreeSet<_>>(),
            properties
        );
        let mut used = BTreeSet::new();
        for (tool, args) in examples().into_iter().filter(|(tool, _)| *tool == name) {
            let keys: BTreeSet<String> = args
                .as_object()
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default();
            assert!(
                keys.is_subset(&properties),
                "{tool}: example uses an undeclared argument"
            );
            assert!(
                required.is_subset(&keys),
                "{tool}: example lacks a required argument"
            );
            let got = decode(tool, &args.to_string());
            assert!(got.is_ok(), "{tool}: {got:?}");
            // An argument the schema does not declare is refused, and so is
            // each required one left out.
            let mut extra = args.clone();
            extra["unknown_argument"] = json!(1);
            assert!(
                decode(tool, &extra.to_string()).is_err(),
                "{tool}: undeclared accepted"
            );
            for key in &required {
                let mut less = args.clone();
                less.as_object_mut().map(|m| m.remove(key));
                assert!(
                    decode(tool, &less.to_string()).is_err(),
                    "{tool}: {key} not required"
                );
            }
            used.extend(keys);
        }
        assert_eq!(
            used, properties,
            "{name}: an argument no example uses, or an example beyond the schema"
        );
    }
}

#[test]
fn a_commit_is_named_by_its_first_line_with_its_paths_sorted_and_once() {
    let args = json!({"message": "Say two\n\nand why", "paths": ["b", "a", "b"]});
    let got = decode("commit", &args.to_string()).map(|call| (call.kind, call.subject, call.args));
    let expected = json!({"message": "Say two\n\nand why", "paths": ["a", "b"], "branch": null});
    assert_eq!(
        got,
        Ok((Kind::Commit, "Say two".to_owned(), expected.to_string()))
    );
    for bad in [
        json!({"message": "\nno first line", "paths": ["a"]}),
        json!({"message": "x", "paths": [""]}),
        json!({"message": "x", "paths": "a"}),
    ] {
        assert!(decode("commit", &bad.to_string()).is_err(), "{bad}");
    }
}

#[test]
fn spawn_reaches_the_engines_parser_as_it_was_written() {
    let got = decode(
        "spawn",
        r#"{"profile":"reviewer","prompt":"review \"it\"\nnow","tree":"own","askable":["network","folders"]}"#,
    );
    let wire = got.unwrap_or_else(|why| panic_free(&why));
    assert_eq!((wire.tool, wire.kind), ("spawn", Kind::Spawn));
    assert_eq!(wire.subject, "reviewer");
    let read = options(&wire.args);
    assert_eq!(read.task, "review \"it\"\nnow");
    assert!(read.own && read.write);
    assert_eq!(read.askable, ["network", "folders"]);
    let shared = decode(
        "spawn",
        r#"{"profile":"w","prompt":"edit","tree":"shared"}"#,
    )
    .unwrap_or_else(|why| panic_free(&why));
    let read = options(&shared.args);
    assert!(
        read.write && !read.own,
        "shared: the child writes in the parent's tree"
    );
    let plain =
        decode("spawn", r#"{"name":"r","prompt":"look"}"#).unwrap_or_else(|why| panic_free(&why));
    let read = options(&plain.args);
    assert!(!read.write && !read.own && read.askable.is_empty());
    assert_eq!(read.task, "look");
    for bad in [
        r#"{"profile":"r","prompt":"x","tree":"mine"}"#,
        r#"{"profile":"r","prompt":"x","askable":"network"}"#,
        r#"{"profile":"r"}"#,
        r#"{"prompt":"x"}"#,
        r#"{"profile":"r","name":"r","prompt":"x"}"#,
    ] {
        assert!(decode("spawn", bad).is_err(), "{bad}");
    }
}

fn panic_free(why: &str) -> crate::provider::tools::Decoded {
    crate::provider::tools::Decoded {
        tool: "none",
        kind: Kind::Read,
        subject: why.to_owned(),
        args: String::new(),
    }
}

#[test]
fn mail_and_adopt_reach_the_engine_as_it_reads_them() {
    let mail =
        decode("mail", r#"{"to":"main/a","text":"hi"}"#).unwrap_or_else(|why| panic_free(&why));
    assert_eq!((mail.tool, mail.kind), ("mail", Kind::Mail));
    assert_eq!(
        (mail.subject.as_str(), mail.args.as_str()),
        ("main/a", "hi")
    );
    let adopt = decode("adopt", r#"{"agent":"main/a"}"#).unwrap_or_else(|why| panic_free(&why));
    assert_eq!((adopt.tool, adopt.kind), ("adopt", Kind::Write));
    assert_eq!(adopt.subject, "main/a");
}

/// A resumed conversation writes the model's earlier calls again from what
/// the journal holds; read back, each is the same call.
#[test]
fn a_call_written_again_is_the_same_call() -> Result<(), String> {
    use crate::provider::tools::again::encode;
    let mut more = examples();
    more.extend([
        ("read", json!({"path": "a.rs"})),
        ("read", json!({"path": "a.rs", "plain": true})),
        (
            "read",
            json!({"path": "a.rs", "range": "L1-L2", "plain": true}),
        ),
        ("run", json!({"command": "ls"})),
        ("search", json!({"pattern": "--paths"})),
        (
            "spawn",
            json!({"profile": "p", "prompt": "t", "tree": "shared"}),
        ),
        ("spawn", json!({"profile": "p", "prompt": "t"})),
    ]);
    for (tool, arguments) in more {
        let call = decode(tool, &arguments.to_string())?;
        let again = encode(tool, &call.subject, &call.args);
        assert_eq!(decode(tool, &again)?, call, "{tool}: {again}");
    }
    Ok(())
}

/// #907, #914: what a model has to know to call these right is in the
/// schema, and says what the tool does.
#[test]
fn the_time_of_a_command_and_the_globs_of_a_listing_are_described() {
    let said = |tool: &str, argument: &str| {
        let list = definitions();
        let found = list.iter().find(|def| def["name"] == tool);
        found
            .and_then(|def| def["parameters"]["properties"][argument]["description"].as_str())
            .unwrap_or_default()
            .to_owned()
    };
    assert_eq!(
        said("run", "timeout_s"),
        format!(
            "seconds before the command is stopped with everything it started: {} when left out, {} at most; the operator can stop it sooner with Esc",
            crate::tools::run::args::DEFAULT_TIMEOUT_S,
            crate::tools::run::args::MOST_TIMEOUT_S
        )
    );
    let paths = said("search", "paths");
    assert!(
        paths.contains("`*` is every file") && paths.contains("`src/` is one folder"),
        "{paths}"
    );
}

/// The host signs a report with the model that made it; the call written
/// again does not say it.
#[test]
fn a_reports_model_is_the_hosts_to_say() -> Result<(), String> {
    use crate::provider::tools::{again::encode, signed};
    let written = json!({"about": "a", "kind": "bug", "title": "t", "expected": "e", "got": "g"});
    let call = decode("report", &written.to_string())?;
    let args = signed(&call.args, "model-9");
    let value: Value = serde_json::from_str(&args).map_err(|e| e.to_string())?;
    assert_eq!(value["model"], "model-9");
    let again = encode("report", &call.subject, &args);
    assert_eq!(decode("report", &again)?, call);
    Ok(())
}

/// A report about any tool of the harness is filed under its name (#889).
#[test]
fn every_tool_is_a_name_a_report_knows() {
    for def in definitions() {
        let name = def["name"].as_str().unwrap_or_default();
        assert!(
            writfold_kb::report::declared(name),
            "{name}: not in report/about.rs"
        );
    }
}

/// The model is told which shell reads a line, and whose home it sees
/// (#1312), in no more than a sentence or two each.
/// Where a child runs and what it does not see (#1585).
#[test]
fn spawn_says_where_its_child_runs() {
    let defs = definitions();
    let spawn = defs.iter().find(|def| def["name"] == "spawn");
    let said = spawn.and_then(|def| def["description"].as_str());
    let said = said.unwrap_or_default();
    for sentence in [
        "A child's commands run in the sandbox unless it holds every right in `open`.",
        "`$HOME` there is not yours: give full paths, and name in the task every folder outside the work tree it must read.",
    ] {
        assert!(said.contains(sentence), "{said}");
    }
}

#[test]
fn the_run_tool_says_its_shell_and_its_home() {
    let list = definitions();
    let run = list.iter().find(|def| def["name"] == "run");
    let about = run
        .and_then(|def| def["description"].as_str())
        .unwrap_or_default();
    for want in [
        "read by `sh`, not Bash",
        "`~` and `$HOME` are an empty scratch folder",
    ] {
        assert!(about.contains(want), "{want}");
    }
    assert!(about.split_whitespace().count() <= 120, "{about}");
}

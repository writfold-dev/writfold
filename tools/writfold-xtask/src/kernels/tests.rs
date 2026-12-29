use super::{judge, links, mark::FnSpan, resolve_reachability};
use std::collections::{BTreeMap, BTreeSet};

fn link(function: &str, runs: bool, issue: Option<u64>) -> links::Link {
    links::Link {
        function: function.to_owned(),
        theorem: format!("Writfold.Core.Conform.{function}_implements"),
        runs,
        issue,
        line: 10,
    }
}

#[test]
fn planted_uncalled_link_fails_and_runs_false_passes() {
    let links = vec![link("native.mode.keeps", true, None)];
    let reached = BTreeSet::new();
    let verdict = judge(&links, &reached, BTreeSet::new());
    assert!(!verdict.ok());
    assert_eq!(verdict.unreached.len(), 1);
    assert_eq!(verdict.unreached[0].function, "native.mode.keeps");

    let not_run = vec![link("native.mode.keeps", false, Some(1692))];
    let verdict = judge(&not_run, &reached, BTreeSet::new());
    assert!(verdict.ok());
    assert_eq!(verdict.not_run, 1);
}

#[test]
fn runs_false_on_called_function_fails() {
    let links = vec![link("native.mode.keeps", false, Some(1692))];
    let reached = BTreeSet::from(["native.mode.keeps".to_owned()]);
    let verdict = judge(&links, &reached, BTreeSet::new());
    assert!(!verdict.ok());
    assert_eq!(verdict.reached_not_run.len(), 1);
}

#[test]
fn dead_core_caller_does_not_mark_callee_reached() {
    let mut spans = BTreeMap::new();
    spans.insert(
        "crates/writfold-core/src/demo.rs".to_owned(),
        vec![
            FnSpan {
                path: "demo.live".to_owned(),
                start_line: 1,
                end_line: 10,
            },
            FnSpan {
                path: "demo.dead".to_owned(),
                start_line: 12,
                end_line: 20,
            },
        ],
    );
    let stdout = concat!(
        r#"{"reason":"compiler-message","message":{"code":{"code":"deprecated"},"message":"probe:demo.live","spans":[{"file_name":"apps/writfold-agent/src/main.rs","line_start":5,"is_primary":true}]}}"#,
        "\n",
        r#"{"reason":"compiler-message","message":{"code":{"code":"deprecated"},"message":"probe:demo.helper","spans":[{"file_name":"crates/writfold-core/src/demo.rs","line_start":4,"is_primary":true}]}}"#,
        "\n",
        r#"{"reason":"compiler-message","message":{"code":{"code":"deprecated"},"message":"probe:demo.dead_helper","spans":[{"file_name":"crates/writfold-core/src/demo.rs","line_start":15,"is_primary":true}]}}"#,
        "\n",
    );
    let reached = resolve_reachability(stdout, &spans);
    assert!(reached.contains("demo.live"));
    assert!(reached.contains("demo.helper"));
    assert!(!reached.contains("demo.dead"));
    assert!(!reached.contains("demo.dead_helper"));
}

#[test]
fn parses_links() {
    let toml = r#"
[[link]]
function = "native.task.start"
runs = false
issue = 989
theorem = "Writfold.Core.Conform.task_start_implements"

[[link]]
function = "native.mode.keeps"
theorem = "Writfold.Core.Conform.mode_keeps_implements"
"#;
    let parsed = links::parse(toml);
    assert!(parsed.is_ok());
    let parsed = parsed.unwrap_or_default();
    assert_eq!(parsed.len(), 2);
    assert!(!parsed[0].runs && parsed[0].issue == Some(989));
    assert!(parsed[1].runs && parsed[1].issue.is_none());
}

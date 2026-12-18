//! More refusal tapes: what Core's sentences carry.
use super::{Key, MAIN, Site, Step, TESTER, concat, parts, prompt, refused, start, tester, text};

pub fn refusals() -> Vec<(&'static str, Vec<Step>)> {
    vec![
        (
            "refusal_owes_with_next",
            concat(vec![
                vec![prompt("edit")],
                vec![refused(
                    Some(("edit", "src/config.rs")),
                    Site::PreTool,
                    "owes: a read of docs/rust.md; next: read docs/rust.md",
                    Some("read docs/rust.md"),
                    Some(parts(
                        "guidelines-first",
                        Some("a read of docs/rust.md; next: read docs/rust.md"),
                        ".writfold/guards/guidelines-first.toml",
                        false,
                        1,
                    )),
                )],
            ]),
        ),
        (
            "refusal_sentence_with_next",
            concat(vec![
                vec![prompt("edit")],
                vec![refused(
                    Some(("edit", "src/config.rs")),
                    Site::PreTool,
                    "guard lookup (deny): owes: a read of docs; next: run `x` (rule: .writfold/guards/lookup.toml)",
                    Some("run `x`"),
                    None,
                )],
            ]),
        ),
    ]
}

/// The picker's tapes: a press, and a stop that waits for its answer.
pub fn picker() -> Vec<(&'static str, Vec<Step>)> {
    let key = |key| vec![Step::Key(key)];
    let mut busy = tester();
    busy.push(start(TESTER, 9, "run", "cargo test -p harbor timeout"));
    vec![
        (
            "agent_clicked_open",
            concat(vec![
                vec![prompt("go"), text(MAIN, "spawning")],
                busy.clone(),
                vec![text(TESTER, "running the timeout tests")],
                key(Key::Click(TESTER)),
                key(Key::Click(TESTER)),
            ]),
        ),
        (
            "agent_stop_asked",
            concat(vec![busy.clone(), key(Key::Down), key(Key::Stop)]),
        ),
    ]
}

/// A stop refusal, a call the host met itself, and a refusal with no parts.
pub fn other_refusals() -> Vec<Step> {
    vec![
        refused(
            None,
            Site::Stop,
            "writfold guard rule finish-with-gates: owes: gate unit [open]; the turn continues at most 2 times, then ends with this owed",
            Some("writfold kb gate run unit"),
            None,
        ),
        refused(
            Some(("edit", "src/config.rs")),
            Site::PreTool,
            "this call owes the skill rust: the harness loaded it, recorded it and put it in your context; decide again with it",
            Some("retry the call if the skill still calls for it"),
            None,
        ),
        refused(
            Some((
                "edit",
                "docs/a-very-long-path/that/keeps/going/and/going/until/it/has/to/wrap/under/its/own/text.md",
            )),
            Site::PreTool,
            "the pre-tool site did not answer before its deadline; an undecided site never passes",
            None,
            None,
        ),
    ]
}

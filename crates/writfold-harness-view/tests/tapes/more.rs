//! More refusal tapes: what Core's sentences carry.
use super::{
    Key, MAIN, Site, Step, TESTER, concat, parts, prompt, refused, start, tester, text, v,
};
use writfold_harness::{bus::Sender, event::View, turn::Ended};

fn delta(agent: writfold_harness::id::AgentId, text: &str) -> Step {
    v(View::Delta {
        agent,
        text: text.into(),
    })
}

fn start_packets() -> Vec<(&'static str, Vec<Step>)> {
    let first_start = "Writfold KB brief\n\
kb . KB-wide brief: 0 project(s)\n\
run run-1 [open] Harness session (checkpoint 2026-12-21T22:23:23Z) @runs/run-1/checkpoint.md:2\n\
  note: started by writfold-agent @runs/run-1/checkpoint.md:4\n\
# note: no project matched\n\
# coverage=partial records=3/3 shown=2 q=5f\n\
\n\
Current run (`writfold kb resume --packet`):\n\
run run-1 [open] Harness session @runs/run-1/manifest.json:8 !current\n\
checkpoint 2026-12-21T22:23:23Z entry 1 of 1 @runs/run-1/checkpoint.md:2\n\
  note: started by writfold-agent @runs/run-1/checkpoint.md:4\n\
# note: policy: none configured (continuity only)\n\
# coverage=complete records=3/3 shown=2 omitted=0 q=b5\n";
    let long_note = (1..=65)
        .map(|i| format!("detail{i}"))
        .collect::<Vec<_>>()
        .join(" ");
    let long_packet = format!(
        "Writfold KB brief\n\
# coverage=complete records=4/4 shown=4 q=1a\n\
\n\
Current run (`writfold kb resume --packet`):\n\
run run-2 [open] Fix timeout default @runs/run-2/manifest.json:8 !current\n\
checkpoint 2026-12-21T20:00:00Z entry 3 of 3 @runs/run-2/checkpoint.md:2\n\
  note: {long_note} @runs/run-2/checkpoint.md:4\n\
# coverage=complete records=4/4 shown=4 omitted=0 q=2b\n"
    );
    vec![
        (
            "start_first_run",
            vec![v(View::Injected {
                agent: MAIN,
                source: "session-start".into(),
                text: first_start.into(),
            })],
        ),
        (
            "start_long_note",
            vec![v(View::Injected {
                agent: MAIN,
                source: "session-start".into(),
                text: long_packet,
            })],
        ),
    ]
}

/// The first rows of a new session, and of one gone on with (#913, #952, #984).
fn openings() -> Vec<(&'static str, Vec<Step>)> {
    let new = writfold_harness_view::scene::Opening {
        version: "0.6.0".into(),
        model: "gpt-6.3-astra".into(),
        plan: true,
        folder: "~/work/ledgerlite".into(),
        branch: Some("fix/sign".into()),
        hints: true,
        ..Default::default()
    };
    let again = writfold_harness_view::scene::Opening {
        model: String::new(),
        resumed: Some("s-7f3a9c".into()),
        hints: false,
        ..new.clone()
    };
    let out = writfold_harness_view::scene::Opening {
        plan: false,
        signed_out: true,
        ..new.clone()
    };
    let not_repo = writfold_harness_view::scene::Opening {
        folder: "~/notes".into(),
        branch: None,
        not_repo: true,
        ..new.clone()
    };
    let no_kb = writfold_harness_view::scene::Opening {
        no_kb: true,
        ..new.clone()
    };
    let mut rows = vec![
        ("opening_signed_out", vec![Step::Opened(out)]),
        ("opening", vec![Step::Opened(new), prompt("fix the sign")]),
        ("opening_not_repo", vec![Step::Opened(not_repo)]),
        ("opening_no_kb", vec![Step::Opened(no_kb)]),
    ];
    rows.extend(start_packets());
    rows.extend([
        (
            "refusal_still_owed",
            vec![
                prompt("what is in the README?"),
                refused(
                    None,
                    Site::Stop,
                    "the tests did not run",
                    Some("python3 -m unittest"),
                    Some(writfold_harness::site::Parts {
                        carried: true,
                        ..parts(
                            "tests-before-stop",
                            Some("run the tests"),
                            ".writfold/guards/tests-before-stop.toml",
                            false,
                            1,
                        )
                    }),
                ),
            ],
        ),
        (
            "opening_resumed",
            vec![Step::Opened(again), prompt("go on")],
        ),
    ]);
    rows
}

pub fn refusals() -> Vec<(&'static str, Vec<Step>)> {
    let mut all = openings();
    all.extend([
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
    ]);
    all
}

/// The picker's tapes: a press, and a stop that waits for its answer.
pub fn picker() -> Vec<(&'static str, Vec<Step>)> {
    let key = |key| vec![Step::Key(key)];
    let mut busy = tester();
    busy.push(start(TESTER, 9, "run", "cargo test -p harbor timeout"));
    vec![
        (
            "agent_jumped",
            concat(vec![
                vec![prompt("go"), text(MAIN, "spawning")],
                busy.clone(),
                vec![text(TESTER, "running the timeout tests")],
                key(Key::Jump),
                vec![text(TESTER, "and the negative case")],
            ]),
        ),
        (
            "agent_jumped_back",
            concat(vec![
                vec![prompt("go"), text(MAIN, "spawning")],
                busy.clone(),
                key(Key::Jump),
                key(Key::Esc),
            ]),
        ),
        (
            "words_streaming",
            concat(vec![
                vec![prompt("go")],
                vec![delta(MAIN, "Line 92 falls back "), delta(MAIN, "to 50, so")],
            ]),
        ),
        (
            "words_streamed",
            concat(vec![
                vec![prompt("go")],
                vec![delta(MAIN, "Line 92 falls back "), delta(MAIN, "to 50, so")],
                vec![text(MAIN, "Line 92 falls back to 50, so I changed it.")],
            ]),
        ),
        (
            "words_in_an_opened_child",
            concat(vec![
                vec![prompt("go"), text(MAIN, "spawning")],
                tester(),
                vec![delta(TESTER, "Checking the over")],
                vec![Step::Key(Key::Jump)],
                vec![delta(TESTER, "ride path")],
            ]),
        ),
        (
            "agent_clicked_open",
            concat(vec![
                vec![prompt("go"), text(MAIN, "spawning")],
                busy.clone(),
                vec![text(TESTER, "running the timeout tests")],
                key(Key::Click(writfold_harness_view::picker::Item::Agent(
                    TESTER,
                ))),
                key(Key::Click(writfold_harness_view::picker::Item::Agent(
                    TESTER,
                ))),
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

fn queued(text: &str) -> Step {
    v(View::MailQueued {
        from: Sender::Operator,
        to: TESTER,
        text: text.into(),
    })
}

/// The operator's mail: waiting, delivered with the next request, returned
/// when its recipient ended, and refused outright.
pub fn mail() -> Vec<(&'static str, Vec<Step>)> {
    let mut busy = tester();
    busy.push(start(TESTER, 9, "run", "cargo test -p harbor timeout"));
    let opened = || vec![Step::Key(Key::Down), Step::Key(Key::Enter)];
    let delivered = v(View::MailDelivered {
        from: Sender::Operator,
        to: TESTER,
        text: "also cover TIMEOUT_MS=-1".into(),
    });
    vec![
        (
            "mail_queued",
            concat(vec![
                vec![prompt("go")],
                busy.clone(),
                vec![queued("also cover TIMEOUT_MS=-1")],
                opened(),
            ]),
        ),
        (
            "mail_delivered",
            concat(vec![
                vec![prompt("go")],
                busy.clone(),
                vec![queued("also cover TIMEOUT_MS=-1"), delivered],
                opened(),
            ]),
        ),
        (
            "mail_bounced",
            concat(vec![
                vec![prompt("go")],
                busy,
                vec![
                    queued("also cover TIMEOUT_MS=-1"),
                    v(View::MailBounced {
                        from: Sender::Operator,
                        to: TESTER,
                        text: "also cover TIMEOUT_MS=-1".into(),
                        reason: "its recipient's turn ended before delivery".into(),
                    }),
                    super::ended(TESTER, Ended::Interrupted),
                ],
                opened(),
            ]),
        ),
        (
            "mail_refused",
            concat(vec![
                vec![prompt("go")],
                vec![v(View::MailRefused {
                    from: Sender::Operator,
                    to: "main/gone".into(),
                    text: "x".into(),
                    reason: "no agent at main/gone".into(),
                })],
            ]),
        ),
    ]
}

//! The canned session the mock demo plays: one small fix that meets a
//! refusal before an edit, a stop that owes a gate, and three children at
//! work at once. Every model, time, count and limit is made up.
use super::{Canned, MockPolicy, MockTools, Owed, Reply, ScriptedModel};
use crate::{
    children::{Listed, Told},
    event::{ModelChoice, Stated, Used, Window},
    id::AgentId,
    port::ModelStep,
    site::Site,
    tool::{Coverage, Kind},
};

/// The operator's prompt.
pub const PROMPT: &str = "Restore the 5 ms default and have a reviewer check it.";

fn call(tool: &str, kind: Kind, subject: &str, args: &str) -> ModelStep {
    ModelStep::Call {
        tool: tool.to_owned(),
        kind,
        subject: subject.to_owned(),
        args: args.to_owned(),
    }
}

fn text(text: &str) -> ModelStep {
    ModelStep::Text(text.to_owned())
}

/// The question the demo puts to the operator: a call of the `ask` tool.
fn ask() -> ModelStep {
    let says = [
        (
            "5 ms everywhere",
            "what D-014 says; tests/slow.rs gets an explicit TIMEOUT_MS",
        ),
        (
            "5 ms, and 50 ms in tests",
            "keeps the fixture as it is; adds a second constant",
        ),
        ("Leave 50 ms", "and record a decision that replaces D-014"),
    ];
    let question = crate::question::Question {
        text: "Which default should the loader fall back to?".into(),
        options: says
            .iter()
            .map(|(a, b)| ((*a).into(), (*b).into()))
            .collect(),
        many: false,
        typed: true,
        grant: false,
    };
    call("ask", Kind::Ask, &question.text, &question.encode())
}

/// The scripted model: the main agent and the reviewer it spawns.
pub fn model() -> ScriptedModel {
    build(false)
}

/// The same session, ending in a question to the operator and a command
/// outside the sandbox: the interactive demo's, where there is an operator.
pub fn model_asking() -> ScriptedModel {
    build(true)
}

/// What the host would tell of models: the session's, and the two a child
/// may be given.
pub fn models() -> Told {
    let listed = |id: &str| Listed {
        id: id.into(),
        ..Listed::default()
    };
    Told {
        session: ModelChoice {
            id: "demo-large".into(),
            effort: Some("high".into()),
        },
        operator: vec![listed("demo-medium"), listed("demo-small")],
        ..Told::default()
    }
}

/// What a response reported: `input` tokens, most of them cached, and
/// `output`.
fn used(input: u64, output: u64) -> ModelStep {
    ModelStep::Usage(Used {
        total: Some(input.saturating_add(output)),
        input: Some(input),
        cached: Some(input.saturating_sub(input.div_euclid(5))),
        written: None,
        output: Some(output),
        after: None,
    })
}

/// A weekly limit with 62% of it left.
fn limit() -> ModelStep {
    ModelStep::Stated(Box::new(Stated {
        at: 0,
        windows: vec![Window {
            name: "weekly".into(),
            length: Some(604_800),
            used: Some(3_800),
            left: None,
            resets: None,
        }],
    }))
}

fn spawn(name: &str, model: &str, effort: &str, task: &str) -> ModelStep {
    let args = format!(r#"{{"task":"{task}","model":"{model}","effort":"{effort}"}}"#);
    call("spawn", Kind::Spawn, name, &args)
}

fn read(subject: &str) -> ModelStep {
    call("read", Kind::Read, subject, "")
}

/// One child's turns: it reads, says what it found and ends.
fn child(reads: &[(&str, &str)], found: &str, tokens: u64) -> Vec<Vec<ModelStep>> {
    let mut turns: Vec<Vec<ModelStep>> = (reads.iter())
        .map(|(doing, subject)| vec![text(doing), read(subject), used(tokens, 180)])
        .collect();
    turns.push(vec![text(found), used(tokens, 340), ModelStep::Done]);
    turns
}

fn build(asking: bool) -> ScriptedModel {
    let mut model = ScriptedModel::default();
    let edit = || {
        call(
            "edit",
            Kind::Write,
            "src/config.rs",
            "unwrap_or(50) -> unwrap_or(5)",
        )
    };
    let agreed = "unit is satisfied on this change and the three agree.\n";
    let mut turns = vec![
        vec![
            limit(),
            text("The default lives in the config loader. Reading it first.\n"),
            call("read", Kind::Read, "src/config.rs", "lines 90-95"),
            used(38_200, 210),
        ],
        vec![
            text("Line 92 falls back to 50. Changing it to 5.\n"),
            edit(),
            used(41_900, 260),
        ],
        vec![read("docs/rust.md"), used(43_100, 90)],
        vec![edit(), used(47_600, 150)],
        vec![
            text("The default is 5 ms again. Done.\n"),
            used(48_300, 120),
            ModelStep::Done,
        ],
        vec![
            text("Running the gate, and having the change checked meanwhile.\n"),
            call("kb", Kind::Kb, "gate run unit", ""),
            spawn(
                "reviewer",
                "demo-medium",
                "high",
                "Does an explicit override still win?",
            ),
            spawn("tester", "demo-small", "low", "Run the loader tests."),
            spawn("docs", "demo-small", "medium", "Is the default documented?"),
            used(52_800, 420),
        ],
        vec![text(agreed), used(61_400, 380), ModelStep::Done],
    ];
    if asking {
        turns.pop();
        turns.extend([
            vec![text(agreed), ask(), used(61_400, 380)],
            vec![call(
                "run",
                Kind::Shell,
                "gh pr create --fill --base main",
                r#"{"outside":true,"why":"gh needs its login and the network"}"#,
            )],
            vec![text("The pull request step is settled.\n"), ModelStep::Done],
        ]);
    }
    model.script(AgentId::MAIN, turns);
    model.script(
        AgentId(1),
        child(
            &[
                ("Reading the changed lines.\n", "src/config.rs"),
                ("Checking the guideline for fallbacks.\n", "docs/rust.md"),
                ("Looking for other callers.\n", "src/config.rs"),
                ("Reading the test that sets it.\n", "tests/slow.rs"),
            ],
            "An explicit TIMEOUT_MS still wins; only the fallback changed.\n",
            18_400,
        ),
    );
    model.script(
        AgentId(2),
        child(
            &[("Finding the loader's tests.\n", "tests/slow.rs")],
            "The loader's tests pass with the 5 ms default.\n",
            9_100,
        ),
    );
    model.script(
        AgentId(3),
        child(
            &[("Searching the guideline.\n", "docs/rust.md")],
            "The guideline asks for a tested fallback, and there is one.\n",
            6_700,
        ),
    );
    model
}

/// The toy policy: read the guideline before editing Rust, and do not end
/// the turn while the unit gate is owed.
pub fn policy() -> MockPolicy {
    MockPolicy {
        owed: vec![
            Owed {
                site: Site::PreTool,
                agent: None,
                kind: Some(Kind::Write),
                subject: ".rs",
                until: "read docs/rust.md",
                reason: "rule guidelines-first: an edit to **/*.rs owes a whole read of docs/rust.md since the last cut",
                fix: "read docs/rust.md",
                rule: Some([
                    "guidelines-first",
                    "a whole read of docs/rust.md since the last cut",
                    ".writfold/guards/guidelines-first.toml",
                ]),
            },
            Owed {
                site: Site::Stop,
                agent: Some(AgentId::MAIN),
                kind: None,
                subject: "",
                until: "kb gate run unit",
                reason: "rule finish-with-gates: step fix owes gate unit [open]",
                fix: "kb gate run unit",
                rule: None,
            },
        ],
        ..MockPolicy::default()
    }
}

fn reply(
    subject: &'static str,
    progress: &'static [&'static str],
    text: &'static str,
    source: &'static str,
    coverage: Coverage,
) -> Reply {
    Reply {
        subject,
        progress,
        text,
        source,
        coverage,
    }
}

fn reads() -> Vec<Reply> {
    vec![
        reply(
            "src/config.rs",
            &[],
            "92  let timeout = env.get(\"TIMEOUT_MS\").unwrap_or(50);",
            "src/config.rs@4f2a91c#L90-L95",
            Coverage::Partial { left: 178 },
        ),
        reply(
            "tests/slow.rs",
            &[],
            "14  std::env::set_var(\"TIMEOUT_MS\", \"50\");",
            "tests/slow.rs@4f2a91c#L14",
            Coverage::Partial { left: 61 },
        ),
        reply(
            "docs/rust.md",
            &[],
            "Defaults are explicit and named. A fallback is tested.",
            "docs/rust.md@4f2a91c#L1-L41",
            Coverage::Whole,
        ),
    ]
}

/// The canned tools.
pub fn tools() -> MockTools {
    MockTools {
        tools: vec![
            Canned {
                name: "read",
                kind: Kind::Read,
                replies: reads(),
            },
            Canned {
                name: "edit",
                kind: Kind::Write,
                replies: vec![reply(
                    "src/config.rs",
                    &["92 -     .unwrap_or(50);", "92 +     .unwrap_or(5);"],
                    "edited src/config.rs at line 92",
                    "src/config.rs@worktree#L92",
                    Coverage::Whole,
                )],
            },
            Canned {
                name: "run",
                kind: Kind::Shell,
                replies: vec![reply(
                    "gh pr create --fill --base main",
                    &["Creating pull request for fix/timeout-default into main: #212"],
                    "exit 0 \u{b7} 2.1 s \u{b7} outside the sandbox",
                    "run:gh@demo",
                    Coverage::Unknown,
                )],
            },
            Canned {
                name: "kb",
                kind: Kind::Kb,
                replies: vec![reply(
                    "gate run unit",
                    &["running 144 tests", "test result: ok. 144 passed"],
                    "gate unit [satisfied] 144 passed in 2.1 s",
                    "runs/run-demo/gates/unit-0001.json",
                    Coverage::Whole,
                )],
            },
        ],
    }
}

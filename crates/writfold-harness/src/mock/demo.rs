//! The canned session the mock demo plays: one small fix that meets a
//! refusal before an edit, a reviewer child, and a stop that owes a gate.
use super::{Canned, MockPolicy, MockTools, Owed, Reply, ScriptedModel};
use crate::{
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

/// The scripted model: the main agent and the reviewer it spawns.
pub fn model() -> ScriptedModel {
    let mut model = ScriptedModel::default();
    let edit = || {
        call(
            "edit",
            Kind::Write,
            "src/config.rs",
            "unwrap_or(50) -> unwrap_or(5)",
        )
    };
    model.script(
        AgentId::MAIN,
        vec![
            vec![
                text("The default lives in the config loader. Reading it first.\n"),
                call("read", Kind::Read, "src/config.rs", "lines 90-95"),
            ],
            vec![
                text("Line 92 falls back to 50. Changing it to 5.\n"),
                edit(),
            ],
            vec![call("read", Kind::Read, "docs/rust.md", "")],
            vec![edit()],
            vec![call(
                "spawn",
                Kind::Spawn,
                "reviewer",
                "Review the change to src/config.rs. Does an explicit override still win?",
            )],
            vec![text("The reviewer agrees. Done.\n"), ModelStep::Done],
            vec![call("kb", Kind::Kb, "gate run unit", "")],
            vec![text("unit is satisfied on this change.\n"), ModelStep::Done],
        ],
    );
    model.script(
        AgentId(1),
        vec![
            vec![
                text("Reading the changed lines.\n"),
                call("read", Kind::Read, "src/config.rs", "lines 90-95"),
            ],
            vec![
                text("Checking the guideline for fallbacks.\n"),
                call("read", Kind::Read, "docs/rust.md", ""),
            ],
            vec![
                text("An explicit TIMEOUT_MS still wins; only the fallback changed.\n"),
                ModelStep::Done,
            ],
        ],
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

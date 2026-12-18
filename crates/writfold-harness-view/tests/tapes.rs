//! The tapes: one per screen state the code can reach.
use writfold_harness::{
    event::View,
    id::{AgentId, CallId},
    site::{Parts, Site},
    tool::Status,
    turn::Ended,
};
use writfold_harness_view::{picker::Key, tape::Step};

pub const MAIN: AgentId = AgentId::MAIN;
pub const TESTER: AgentId = AgentId(1);

pub fn v(view: View) -> Step {
    Step::View(view)
}

pub fn main_agent() -> Step {
    v(View::AgentAdded {
        agent: MAIN,
        parent: None,
        name: "main".into(),
    })
}

pub fn tester() -> Vec<Step> {
    vec![
        v(View::AgentAdded {
            agent: TESTER,
            parent: Some(MAIN),
            name: "tester".into(),
        }),
        v(View::AgentStatus {
            agent: TESTER,
            status: "Run(cargo test -p harbor timeout)".into(),
        }),
        v(View::Usage {
            agent: TESTER,
            tokens: 3_200,
        }),
    ]
}

pub fn prompt(text: &str) -> Step {
    v(View::Prompt {
        agent: MAIN,
        text: text.into(),
    })
}

pub fn text(agent: AgentId, text: &str) -> Step {
    v(View::Text {
        agent,
        text: text.into(),
    })
}

pub fn start(agent: AgentId, call: u64, tool: &str, subject: &str) -> Step {
    v(View::CallStarted {
        agent,
        call: CallId(call),
        tool: tool.into(),
        subject: subject.into(),
    })
}

pub fn output(call: u64, chunk: &str) -> Step {
    v(View::CallOutput {
        call: CallId(call),
        chunk: chunk.into(),
    })
}

pub fn finish(call: u64, status: Status, trailer: &str) -> Step {
    v(View::CallFinished {
        call: CallId(call),
        status,
        trailer: trailer.into(),
    })
}

/// A refusal of a call that never started: only the refusal carries its head.
pub fn refused(
    head: Option<(&str, &str)>,
    site: Site,
    reason: &str,
    fix: Option<&str>,
    parts: Option<Parts>,
) -> Step {
    v(View::Refused {
        agent: MAIN,
        call: head.map(|_| CallId(4)),
        site,
        reason: reason.into(),
        fix: fix.map(Into::into),
        head: head.map(|(tool, subject)| (tool.to_owned(), subject.to_owned())),
        parts,
    })
}

pub fn parts(rule: &str, owes: Option<&str>, file: &str, deny: bool, times: u32) -> Parts {
    Parts {
        rule: Some(rule.into()),
        owes: owes.map(Into::into),
        file: Some(file.into()),
        deny,
        times,
    }
}

pub fn ended(agent: AgentId, how: Ended) -> Step {
    v(View::TurnEnded { agent, how })
}

fn long_answer() -> &'static str {
    "The timeout default was changed from 5 ms to 50 ms in the last release, \
     and nothing in the tests pins it, so the change went unnoticed until a \
     slow runner failed twice in one week."
}

fn read_partial() -> Vec<Step> {
    vec![
        start(MAIN, 1, "read", "src/config.rs"),
        output(1, "90  fn timeout() -> Duration {"),
        output(1, "91      env::var(\"TIMEOUT_MS\")"),
        finish(
            1,
            Status::Ok,
            "# coverage=partial left=178 source=file:src/config.rs@4f2a91c record=ledger:4",
        ),
    ]
}

fn edit_applied() -> Vec<Step> {
    vec![
        start(MAIN, 2, "edit", "src/config.rs"),
        output(
            2,
            "- .unwrap_or(Duration::from_millis(50))\n+ .unwrap_or(Duration::from_millis(5))",
        ),
        finish(
            2,
            Status::Ok,
            "# coverage=complete source=file:src/config.rs@9d0c record=ledger:6",
        ),
    ]
}

fn run_streaming() -> Vec<Step> {
    let mut tape = vec![start(MAIN, 3, "run", "cargo test -p harbor")];
    tape.extend((1..=9).map(|n| output(3, &format!("test timeout::case_{n} ... ok"))));
    tape
}

const SENTENCE: &str = "writfold guard rule guidelines-first (deny): owes: a read of docs/rust.md, reported by the harness; next: read docs/rust.md (rule: .writfold/guards/guidelines-first.toml)";
const GUIDE: &str = ".writfold/guards/guidelines-first.toml";

fn owed(times: u32) -> Step {
    refused(
        Some(("edit", "src/config.rs")),
        Site::PreTool,
        SENTENCE,
        Some("read docs/rust.md"),
        Some(parts(
            "guidelines-first",
            Some("a read of docs/rust.md, reported by the harness"),
            GUIDE,
            false,
            times,
        )),
    )
}

fn deny(times: u32) -> Step {
    refused(
        Some(("run", "git push origin main")),
        Site::PreTool,
        "writfold guard rule no-push (deny): owes: never; (rule: .writfold/guards/no-push.toml)",
        Some("none for an agent: rule no-push denies this call; choose another call"),
        Some(parts(
            "no-push",
            Some("never"),
            ".writfold/guards/no-push.toml",
            true,
            times,
        )),
    )
}

/// An owed refusal shown twice; a rule's own deny shown twice.
fn refusals() -> Vec<Step> {
    vec![owed(1), owed(2), deny(1), deny(2)]
}

/// A stop refusal, a call the host met itself, and a refusal with no parts.
fn other_refusals() -> Vec<Step> {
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

fn host_block() -> Vec<Step> {
    vec![
        v(View::Injected {
            agent: MAIN,
            source: "skill:rust".into(),
            text: "Rust guidelines pinned (4 rules)\nplan spliced: 3 steps".into(),
        }),
        v(View::Notice {
            agent: MAIN,
            text: "context cut at 18%".into(),
        }),
    ]
}

fn concat(parts: Vec<Vec<Step>>) -> Vec<Step> {
    let mut tape = vec![main_agent()];
    parts.into_iter().for_each(|part| tape.extend(part));
    tape
}

/// Every tape, named: the file under `golden/` holding its frames.
pub fn all() -> Vec<(&'static str, Vec<Step>)> {
    let key = |key| vec![Step::Key(key)];
    let mut busy = tester();
    busy.push(start(TESTER, 9, "run", "cargo test -p harbor timeout"));
    vec![
        ("idle", concat(vec![])),
        (
            "prompt",
            concat(vec![vec![prompt("Restore the 5 ms default")]]),
        ),
        (
            "streaming",
            concat(vec![vec![prompt("why"), text(MAIN, long_answer())]]),
        ),
        (
            "running_call",
            concat(vec![vec![prompt("run")], run_streaming()]),
        ),
        (
            "read_partial",
            concat(vec![vec![prompt("read")], read_partial()]),
        ),
        (
            "edit_applied",
            concat(vec![vec![prompt("edit")], edit_applied()]),
        ),
        ("refusals", concat(vec![vec![prompt("edit")], refusals()])),
        (
            "refusals_other",
            concat(vec![vec![prompt("edit")], other_refusals()]),
        ),
        ("host_block", concat(vec![host_block()])),
        ("agent_rows", concat(vec![vec![prompt("go")], busy.clone()])),
        ("agent_list", concat(vec![busy.clone(), key(Key::Down)])),
        (
            "agent_opened",
            concat(vec![
                vec![prompt("go"), text(MAIN, "spawning")],
                busy.clone(),
                vec![text(TESTER, "running the timeout tests")],
                key(Key::Down),
                key(Key::Enter),
            ]),
        ),
        (
            "ended_owing",
            concat(vec![
                vec![prompt("finish")],
                other_refusals(),
                vec![ended(MAIN, Ended::Unsettled)],
            ]),
        ),
        (
            "finished",
            concat(vec![
                vec![prompt("go"), text(MAIN, "done")],
                vec![ended(MAIN, Ended::Settled)],
            ]),
        ),
    ]
}

//! The agent rows (#947): at work, ended, folded, nested, and what a
//! finished spawn cost.
use super::*;
use writfold_harness::event::{Spent, Used};

fn child(id: u32, parent: AgentId, name: &str) -> Step {
    v(View::AgentAdded {
        agent: AgentId(id),
        parent: Some(parent),
        name: name.into(),
    })
}

fn used(id: u32, requests: u64, granted: Option<u64>, total: u64) -> Step {
    v(View::Usage {
        agent: AgentId(id),
        spent: Spent {
            requests,
            answered: requests,
            failed: 0,
            granted,
            used: Used::of(total),
        },
        context: None,
    })
}

/// Main at work and four children, each at something else.
fn at_work() -> Vec<Step> {
    let (scout, reviewer, tester) = (AgentId(1), AgentId(2), AgentId(3));
    vec![
        main_agent(),
        used(0, 1, None, 4_000),
        prompt("go"),
        Step::Frame(0),
        start(MAIN, 1, "spawn", "reviewer"),
        child(2, MAIN, "reviewer"),
        start(MAIN, 2, "spawn", "tester"),
        child(3, MAIN, "tester"),
        used(0, 2, None, 23_400),
        Step::Frame(187_000),
        text(reviewer, "The override still wins."),
        used(2, 9, Some(20), 48_700),
        start(tester, 3, "run", "cargo test -p harbor timeout"),
        used(3, 4, Some(20), 9_900),
        start(MAIN, 4, "spawn", "scout"),
        child(1, MAIN, "scout"),
        v(View::Prompt {
            agent: scout,
            text: "look".into(),
            places: Vec::new(),
            blocks: Vec::new(),
        }),
        Step::Frame(246_000),
        child(4, tester, "fixer"),
        Step::Frame(252_000),
    ]
}

fn ended_rows() -> Vec<Step> {
    let mut tape = at_work();
    tape.extend([
        ended(AgentId(1), Ended::Settled),
        ended(AgentId(2), Ended::Interrupted),
        ended(AgentId(3), Ended::Unsettled),
        Step::Frame(260_000),
        used(4, 2, Some(10), 1_200_000),
        Step::Frame(900_000),
    ]);
    tape
}

fn many() -> Vec<Step> {
    let mut tape = at_work();
    for id in 5..=7 {
        tape.push(child(id, MAIN, "tester"));
        tape.push(start(
            AgentId(id),
            u64::from(id) + 10,
            "read",
            "src/retry.rs",
        ));
        tape.push(used(id, 2, Some(40), 32_100));
    }
    tape.push(Step::Frame(300_000));
    tape
}

fn focused_with_mail() -> Vec<Step> {
    let mut tape = at_work();
    tape.push(v(View::MailQueued {
        from: writfold_harness::bus::Sender::Operator,
        to: AgentId(3),
        text: "run the slow ones too".into(),
    }));
    tape.extend([Key::Down, Key::Down].map(Step::Key));
    tape
}

fn opened() -> Vec<Step> {
    let mut tape = at_work();
    tape.extend([Key::Down, Key::Enter].map(Step::Key));
    tape
}

fn cost(uncertain: u8) -> Vec<Step> {
    let line = format!(
        "settled\nAll green.\n# agent=tester calls=4 reads=1 edits=0 runs=3 refused=0 uncertain={uncertain} requests=3/20 tokens=9.9k"
    );
    vec![
        main_agent(),
        prompt("go"),
        start(MAIN, 1, "spawn", "tester"),
        Step::Frame(1_000),
        Step::Frame(66_000),
        output(1, &line),
        finish(
            1,
            Status::Ok,
            "# coverage=complete source=agent:1 record=ledger:s-1#19",
        ),
    ]
}

pub fn all() -> Vec<(&'static str, Vec<Step>)> {
    vec![
        ("rows_at_work", at_work()),
        ("rows_ended", ended_rows()),
        ("rows_many", many()),
        ("rows_focused_with_mail", focused_with_mail()),
        ("rows_opened", opened()),
        ("spawn_cost", cost(0)),
        ("spawn_cost_uncertain", cost(1)),
    ]
}

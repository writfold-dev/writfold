//! Cutting a conversation (#457): the newest items stay, the operator's
//! prompts stay verbatim, no result is parted from its call, and a cut
//! that is refused changes nothing.
use crate::provider::history::{History, Item};
use writfold_harness::{
    event::{Cut, Released},
    id::{AgentId, CallId},
    tool::{Coverage, Outcome, Receipt, Status},
};

fn outcome() -> Outcome {
    Outcome {
        status: Status::Ok,
        text: "bytes".into(),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Whole,
            lines: None,
        },
    }
}

/// A conversation of `rounds` calls, each answered, after one prompt.
fn talked(history: &mut History, agent: AgentId, rounds: u64) {
    history.release(
        agent,
        &[Released::Prompt {
            text: "never touch src/lib.rs".into(),
        }],
    );
    for n in 0..rounds {
        history.said(
            agent,
            "",
            vec![(format!("call_{n}"), "read".into(), "{}".into())],
        );
        history.release(
            agent,
            &[Released::Result {
                call: CallId(n),
                outcome: outcome(),
            }],
        );
    }
}

#[test]
fn a_cut_keeps_the_newest_and_every_operator_prompt_and_pairs_results_with_calls() {
    let agent = AgentId::MAIN;
    let mut history = History::default();
    talked(&mut history, agent, 6);
    history.release(
        agent,
        &[Released::Prompt {
            text: "now the tests".into(),
        }],
    );
    talked_more(&mut history, agent);
    let before = history.items(agent).len();
    let cut = history.cut(agent, 3, (10, 1_000_000));
    assert!(matches!(cut, Cut::Done { .. }), "{cut:?}");
    let (dropped, kept) = match cut {
        Cut::Done { dropped, kept } => (dropped, kept),
        _ => (0, 0),
    };
    let items = history.items(agent);
    assert_eq!(items.len(), kept);
    assert!(dropped > 0 && kept < before, "{dropped} {kept} {before}");
    assert!(matches!(&items[0], Item::User(text) if text.starts_with("[context cut]")));
    let prompts: Vec<&str> = items
        .iter()
        .filter_map(|item| match item {
            Item::Prompt(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(prompts, ["never touch src/lib.rs", "now the tests"]);
    // The kept part never starts with a result.
    let first_kept = items
        .iter()
        .find(|item| !matches!(item, Item::User(_) | Item::Prompt(_)));
    assert!(
        !matches!(first_kept, Some(Item::Output { .. })),
        "{first_kept:?}"
    );
}

fn talked_more(history: &mut History, agent: AgentId) {
    for n in 10..13 {
        history.said(
            agent,
            "",
            vec![(format!("call_{n}"), "read".into(), "{}".into())],
        );
        history.release(
            agent,
            &[Released::Result {
                call: CallId(n),
                outcome: outcome(),
            }],
        );
    }
}

#[test]
fn an_open_call_or_rows_that_do_not_fit_leave_the_conversation_alone() {
    let agent = AgentId::MAIN;
    let mut history = History::default();
    talked(&mut history, agent, 4);
    let before = history.items(agent).to_vec();
    // The rows owed exceed the room: stop, never drop an obligation.
    assert_eq!(history.cut(agent, 2, (500, 100)), Cut::Tiny);
    assert_eq!(history.items(agent), before);
    // A call still waiting for its result: not between turns.
    history.said(
        agent,
        "",
        vec![("call_x".into(), "read".into(), "{}".into())],
    );
    let open = history.items(agent).to_vec();
    assert_eq!(history.cut(agent, 2, (0, 1_000_000)), Cut::Open);
    assert_eq!(history.items(agent), open);
    // An agent nobody has talked to cannot be cut.
    assert_eq!(history.cut(AgentId(9), 2, (0, 1)), Cut::Unsupported);
}

#[test]
fn a_rewind_drops_the_prompt_and_everything_after_it_and_no_other_agents_rows() {
    let mut history = History::default();
    let ask = |history: &mut History, agent: AgentId, text: &str| {
        history.release(agent, &[Released::Prompt { text: text.into() }]);
        history.said(
            agent,
            "reply",
            vec![(format!("call_{text}"), "read".into(), "{}".into())],
        );
    };
    for text in ["one", "two", "three"] {
        ask(&mut history, AgentId::MAIN, text);
    }
    ask(&mut history, AgentId(1), "child");
    assert!(history.rewind(AgentId::MAIN, 1));
    let kept: Vec<_> = history
        .items(AgentId::MAIN)
        .iter()
        .map(Item::wire)
        .collect();
    assert!(kept.iter().any(|v| v["content"] == "one"));
    assert!(
        kept.iter()
            .all(|v| v["content"] != "two" && v["content"] != "three")
    );
    assert_eq!(history.items(AgentId(1)).len(), 3, "a child is untouched");
    assert!(!history.rewind(AgentId::MAIN, 1), "prompt 1 is gone now");
    assert!(history.rewind(AgentId::MAIN, 0));
    assert!(history.items(AgentId::MAIN).is_empty());
}

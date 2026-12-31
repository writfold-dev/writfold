//! Cutting a conversation (#457): the newest items stay, the operator's
//! prompts stay verbatim, no result is parted from its call, and a cut
//! that is refused changes nothing.
use crate::provider::history::{History, Item, SUMMARY};
use writfold_harness::{
    event::{Cut, Released},
    id::{AgentId, CallId},
    tool::{Coverage, Outcome, Receipt, Status},
};

fn outcome() -> Outcome {
    Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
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
            blocks: Vec::new(),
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
            blocks: Vec::new(),
        }],
    );
    talked_more(&mut history, agent);
    let before = history.items(agent).len();
    let cut = history.cut(agent, 3, (10, 1_000_000), None, false);
    assert!(matches!(cut, Cut::Done { .. }), "{cut:?}");
    let (dropped, kept) = match cut {
        Cut::Done { dropped, kept, .. } => (dropped, kept),
        _ => (0, 0),
    };
    let items = history.items(agent);
    assert_eq!(items.len(), kept);
    assert!(dropped > 0 && kept < before, "{dropped} {kept} {before}");
    assert!(matches!(&items[0], Item::Left(text) if text.starts_with("[context cut]")));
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
        .find(|item| !matches!(item, Item::Left(_) | Item::Prompt(_)));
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
    assert_eq!(history.cut(agent, 2, (500, 100), None, false), Cut::Tiny);
    assert_eq!(history.items(agent), before);
    // A call still waiting for its result: not between turns.
    history.said(
        agent,
        "",
        vec![("call_x".into(), "read".into(), "{}".into())],
    );
    let open = history.items(agent).to_vec();
    assert_eq!(
        history.cut(agent, 2, (0, 1_000_000), None, false),
        Cut::Open
    );
    assert_eq!(history.items(agent), open);
    // An agent nobody has talked to cannot be cut.
    assert_eq!(
        history.cut(AgentId(9), 2, (0, 1), None, false),
        Cut::Unsupported
    );
}

#[test]
fn a_rewind_drops_the_prompt_and_everything_after_it_and_no_other_agents_rows() {
    let mut history = History::default();
    let ask = |history: &mut History, agent: AgentId, text: &str| {
        history.release(
            agent,
            &[Released::Prompt {
                text: text.into(),
                blocks: Vec::new(),
            }],
        );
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

/// A long reply between short prompts: `rounds` of them.
fn long_talk(history: &mut History, rounds: usize) {
    for n in 0..rounds {
        let text = format!("prompt {n}");
        history.release(
            AgentId::MAIN,
            &[Released::Prompt {
                text,
                blocks: Vec::new(),
            }],
        );
        history.said(AgentId::MAIN, &"r".repeat(1_000), Vec::new());
    }
}

fn texts(history: &History) -> Vec<String> {
    let items = history.items(AgentId::MAIN).iter();
    items
        .map(|item| item.wire()["content"].to_string())
        .collect()
}

#[test]
fn a_cut_keeps_by_size_and_a_second_one_finds_nothing_to_drop() {
    let agent = AgentId::MAIN;
    let mut history = History::default();
    long_talk(&mut history, 6);
    let weight = history.weigh(agent, 2_500).unwrap_or_default();
    // Two replies and their prompts fit 2,500 characters, a third does not.
    assert_eq!((weight.keep, weight.dropped), (4, 4));
    let cut = history.cut(agent, weight.keep, (0, 400_000), Some("did things"), false);
    assert_eq!(
        cut,
        Cut::Done {
            dropped: 4,
            kept: 10,
            prompts: 4
        }
    );
    let texts_now = texts(&history);
    assert!(texts_now[1].contains(SUMMARY) && texts_now[1].contains("did things"));
    for n in 0..6 {
        assert!(texts_now.contains(&format!("\"prompt {n}\"")), "{n}");
    }
    let again = history.weigh(agent, 2_500);
    assert_eq!(again.map(|weight| weight.dropped), Some(0));
    // A later cut with no summary of its own keeps the earlier one.
    long_talk(&mut history, 4);
    let keep = history.weigh(agent, 1_500).map_or(0, |weight| weight.keep);
    history.cut(agent, keep, (0, 400_000), None, false);
    let later = texts(&history);
    assert_eq!(later.iter().filter(|t| t.contains("did things")).count(), 1);
    // One with a summary replaces it: the earlier one was in its record.
    long_talk(&mut history, 4);
    let keep = history.weigh(agent, 1_500).map_or(0, |weight| weight.keep);
    let gone: Vec<String> = (history.dropped(agent, keep).iter())
        .map(|item| item.wire().to_string())
        .collect();
    assert!(gone.iter().any(|text| text.contains("did things")));
    history.cut(agent, keep, (0, 400_000), Some("second"), false);
    let last = texts(&history);
    assert!(!last.iter().any(|text| text.contains("did things")));
    assert_eq!(last.iter().filter(|text| text.contains(SUMMARY)).count(), 1);
}

#[test]
fn weigh_closes_no_open_call_and_interrupted_closes_it_before_a_cut() {
    let agent = AgentId::MAIN;
    let mut history = History::default();
    talked(&mut history, agent, 4);
    history.said(
        agent,
        "",
        vec![("call_x".into(), "read".into(), "{}".into())],
    );
    // `weigh` does not close an open call (#1597): a planted close in
    // `weigh` would let `cut` succeed instead of refusing with `Cut::Open`.
    let keep = history.weigh(agent, 10).map_or(0, |weight| weight.keep);
    assert_eq!(
        history.cut(agent, keep, (0, 1_000_000), None, false),
        Cut::Open
    );
    // An interrupt closes the turn's open call when the turn ends.
    history.release(agent, &[Released::Interrupted { call: CallId(99) }]);
    let keep = history.weigh(agent, 10).map_or(0, |weight| weight.keep);
    assert!(matches!(
        history.cut(agent, keep, (0, 1_000_000), None, false),
        Cut::Done { .. }
    ));
    assert!(matches!(
        history.items(agent).last(),
        Some(Item::Output { id, .. }) if id == "call_x"
    ));
}

#[test]
fn ungrouped_items_are_refused_as_parted_not_cut() {
    use writfold_core::native::compact::{Item as Kind, Plan, plan};
    let parted = [Kind::Prompt, Kind::Output, Kind::Said];
    assert_eq!(plan(&parted, 1, 0, 1_000), Plan::Parted);
    let extra_output = [Kind::Call, Kind::Output, Kind::Output];
    assert_eq!(plan(&extra_output, 1, 0, 1_000), Plan::Parted);
}

#[test]
fn a_cut_is_due_by_the_setting_the_window_or_a_fixed_count() {
    use crate::{provider::due_at, roots::At};
    let astra = crate::provider::DEFAULT_MODEL;
    assert_eq!(due_at(None, None, astra), 250_000);
    assert_eq!(due_at(None, None, "unlisted"), 120_000);
    assert_eq!(due_at(None, Some(At::Share(50)), astra), 525_000);
    assert_eq!(due_at(None, Some(At::Share(50)), "unlisted"), 120_000);
    assert_eq!(due_at(None, Some(At::Tokens(9)), astra), 9);
    assert_eq!(due_at(Some(0), Some(At::Tokens(9)), astra), 0);
}

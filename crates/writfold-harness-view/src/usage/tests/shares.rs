//! The cached share and the written row of the Session tab (#912).
use super::{room, table, texts, wide};
use crate::{
    scene::Scene,
    usage::{About, session},
};
use writfold_harness::{
    event::{Spent, View},
    id::AgentId,
};

/// The tab's rows for a main agent that spent `spent`.
fn rows(spent: Spent) -> Vec<crate::line::Line> {
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    scene.apply(&View::Usage {
        agent: AgentId::MAIN,
        spent,
        context: None,
    });
    session::rows(&scene, &About::default(), room(100, wide))
}

fn one() -> Spent {
    Spent {
        requests: 1,
        ..Spent::default()
    }
}

/// A share is a count over a count: said only when both were reported, and
/// `0%` and `100%` only of none and of all. Break: round without a bound.
#[test]
fn a_share_is_never_guessed_and_never_rounds_to_all_or_nothing() {
    for (input, cached, want) in [
        (Some(1000), Some(848), Some("(85%)")),
        (Some(1000), Some(999), Some("(99%)")),
        (Some(1000), Some(1), Some("(1%)")),
        (Some(1000), Some(1000), Some("(100%)")),
        (Some(1000), Some(0), Some("(0%)")),
        (Some(0), Some(0), None),
        (None, Some(5), None),
        (Some(1000), None, None),
    ] {
        let mut spent = one();
        (spent.used.input, spent.used.cached) = (input, cached);
        let rows = rows(spent);
        let last = table(&rows).last().map(|line| line.text.clone());
        let got = (last.unwrap_or_default().split_whitespace())
            .find(|word| word.starts_with('('))
            .map(str::to_owned);
        assert_eq!(got.as_deref(), want, "{input:?} {cached:?}");
    }
}

/// What was written to the cache has a row of its own, and none without a
/// report.
#[test]
fn written_is_shown_only_where_reported() {
    for (written, want) in [(Some(12_300), true), (None, false)] {
        let mut spent = one();
        spent.used.written = written;
        let shown = texts(&rows(spent))
            .iter()
            .any(|row| row.contains("12.3k of the tokens in were written to the cache"));
        assert_eq!(shown, want);
    }
}

/// Break: measure a budget in the answers, so a child stops short of it (#1693).
#[test]
fn a_budget_reads_in_requests_sent() {
    let mut spent = Spent {
        requests: 5,
        answered: 3,
        failed: 2,
        granted: Some(20),
        ..Spent::default()
    };
    let said = session::sent(&spent);
    assert_eq!(said.as_deref(), Some("5 of 20 sent · 2 failed"));
    (spent.granted, spent.failed) = (None, 0);
    assert_eq!(session::sent(&spent), None);
}

#[test]
fn child_first_request_cost_is_shown_beside_later_spend() {
    use writfold_harness::event::{Used, View};
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    scene.apply(&View::AgentAdded {
        agent: AgentId(1),
        parent: Some(AgentId::MAIN),
        name: "reader".into(),
    });
    let first = Spent {
        requests: 1,
        answered: 1,
        granted: Some(10),
        used: Used {
            total: Some(1_100),
            input: Some(900),
            output: Some(200),
            ..Used::default()
        },
        ..Spent::default()
    };
    scene.apply(&View::Usage {
        agent: AgentId(1),
        spent: first,
        context: Some(1_100),
    });
    let later = Spent {
        requests: 3,
        answered: 3,
        granted: Some(10),
        used: Used {
            total: Some(3_400),
            input: Some(2_900),
            output: Some(500),
            ..Used::default()
        },
        ..Spent::default()
    };
    scene.apply(&View::Usage {
        agent: AgentId(1),
        spent: later,
        context: Some(1_500),
    });
    let text = texts(&session::rows(&scene, &About::default(), room(100, wide))).join("\n");
    assert!(
        text.contains("3 of 10 sent · first 900 · later 2.0k in"),
        "{text}"
    );
}

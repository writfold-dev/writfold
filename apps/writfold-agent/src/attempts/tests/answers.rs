//! The operator's answers end a call's uncertainty at once (#1542): the
//! ledger first, then the journal's own line, and the view for the host.
//! An answer that reached the ledger and not the journal, before a kill, is
//! read from the ledger at the next resume.
use super::*;
use writfold_harness::event::View;

fn read_again(w: &World) -> Read {
    crate::journal::read(&w.at())
        .ok()
        .flatten()
        .unwrap_or_default()
}

#[test]
fn reconciling_tells_the_journal_and_the_view_at_once() {
    let w = world("answer-reconcile");
    let held = held_open(&w, true);
    let (said, view) = way::answer(&w.ws, SESSION, &held, "reconcile to a-1.json");
    assert!(said.contains("nothing was run"), "{said}");
    let receipt = "runs/r1/gates/a-1.json".to_owned();
    let call = CallId(1);
    assert_eq!(
        view,
        Some(View::Reconciled {
            call,
            receipt: receipt.clone()
        })
    );
    // No resume came between: the journal says it by itself already.
    let read = read_again(&w);
    assert_eq!(read.settled(), [(call, receipt)]);
    assert!(read.uncertain().is_empty() && read.cut().is_empty());
    assert!(standing(&w.ws, SESSION, &read).may_continue());
}

#[test]
fn abandoning_tells_the_journal_and_the_view_at_once() {
    let w = world("answer-abandon");
    let held = held_open(&w, false);
    let (said, view) = way::answer(&w.ws, SESSION, &held, "abandon the attempt");
    assert!(said.contains("recorded as failed"), "{said}");
    assert_eq!(view, Some(View::Abandoned(CallId(1))));
    let read = read_again(&w);
    assert_eq!(read.given_up(), [CallId(1)]);
    assert!(read.uncertain().is_empty() && read.cut().is_empty());
    assert!(read.settled().is_empty());
    assert!(standing(&w.ws, SESSION, &read).may_continue());
    // It is not running either: it had an attempt, so a ledger that is
    // gone is behind the journal.
    std::fs::remove_dir_all(w.ws.root.join(".git/writfold/attempts")).unwrap_or_default();
    assert_eq!(
        standing(&w.ws, SESSION, &read).held,
        vec![Held::Gap { missing: 1 }]
    );
}

#[test]
fn an_answer_that_ends_no_call_tells_the_journal_nothing() {
    let w = world("answer-leave");
    let held = held_open(&w, false);
    let before = std::fs::read_to_string(w.at()).unwrap_or_default();
    let (_, view) = way::answer(&w.ws, SESSION, &held, "leave it open");
    assert_eq!(view, None);
    assert_eq!(std::fs::read_to_string(w.at()).unwrap_or_default(), before);
    // A gap that is accepted: nothing was learned about the call.
    let w = world("answer-gap");
    let cut = w.journal(&[(1, End::Cut)]);
    let held = standing(&w.ws, SESSION, &cut).held[0].clone();
    assert_eq!(held, Held::Gap { missing: 1 });
    let (said, view) = way::answer(&w.ws, SESSION, &held, "accept the gap");
    assert!(said.contains("accepted") && view.is_none(), "{said}");
    let read = read_again(&w);
    assert_eq!(read.uncertain(), [CallId(1)]);
    assert!(standing(&w.ws, SESSION, &read).may_continue());
    // Both answers that let the session go on without learning say so.
    let lines = Held::Cut {
        run: "r1".into(),
        count: 1,
    };
    for held in [held, lines] {
        let text = way::question(&held).map(|q| format!("{q:?}"));
        assert!(text.unwrap_or_default().contains("stays uncertain"));
    }
}

#[test]
fn an_abandon_that_reached_only_the_ledger_is_read_from_it() {
    let w = world("answer-killed");
    let held = held_open(&w, false);
    // The ledger's close, and the kill before the journal's line.
    let (_, ended) = way::settle(&w.ws, SESSION, &held, "abandon the attempt");
    assert_eq!(ended, Some(way::Ended::Abandoned { call: 1 }));
    let read = read_again(&w);
    assert_eq!(read.uncertain(), [CallId(1)]);
    assert!(read.given_up().is_empty());
    assert_eq!(abandoned(&w.ws, SESSION, &read.uncertain()), [CallId(1)]);
    // An open attempt, a filed one and a call with none are not abandoned.
    let w = world("answer-not");
    w.ledger("r1", &[attempt("a-1", 1)]);
    assert!(abandoned(&w.ws, SESSION, &[CallId(1), CallId(2)]).is_empty());
    let closed = json!({"closed": "a-1", "receipt": "runs/r1/gates/a-1.json"});
    w.ledger("r1", &[attempt("a-1", 1), closed]);
    assert!(abandoned(&w.ws, SESSION, &[CallId(1)]).is_empty());
}

#[test]
fn what_open_went_on_over_is_said_for_a_person() {
    let w = world("answer-open");
    let held = held_open(&w, false);
    assert_eq!(
        held.in_open(),
        "call 1 (gate unit) was cut off and nobody knows how it ended; open went on; /settle answers it"
    );
    let lines = Held::Cut {
        run: "r1".into(),
        count: 2,
    };
    let gap = Held::Gap { missing: 1 };
    for (held, words) in [(lines, "cannot be read"), (gap, "is gone")] {
        let said = held.in_open();
        assert!(
            said.contains(words) && said.ends_with("; open went on; /settle answers it"),
            "{said}"
        );
        // A person's words: nothing of the machine's.
        assert!(
            !said.contains("reconcile") && !said.contains("ledger"),
            "{said}"
        );
    }
}

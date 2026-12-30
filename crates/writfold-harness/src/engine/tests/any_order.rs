//! Answers in any order (#966): the box has a tab for each request, and an
//! answer takes the one it names.
use super::ask::{answer, asked_shell, closed, dispatched, shown};
use super::batch::started;
use crate::event::{Answer, Closure, Event};
use crate::id::{CallId, RequestId};

#[test]
fn an_answer_takes_the_request_it_names_wherever_it_stands() {
    // AnswerByPlace: the answer for the second goes to the first.
    let mut engine = started();
    let out = asked_shell(
        &mut engine,
        &["docker compose up", "npm publish --access public"],
    );
    assert_eq!(shown(&out), [(RequestId(1), 1)], "the front is named");
    assert_eq!(engine.waiting(), [RequestId(1), RequestId(2)]);
    let second = engine.step(answer(&engine, 2, Answer::Once));
    assert_eq!(dispatched(&second), [CallId(2)]);
    assert_eq!(closed(&second), [(RequestId(2), Closure::Answered)]);
    assert_eq!(shown(&second), [], "the front did not change");
    assert_eq!(engine.waiting(), [RequestId(1)]);
    let first = engine.step(answer(&engine, 1, Answer::Refuse));
    assert!(dispatched(&first).is_empty());
    assert!(engine.waiting().is_empty());
}

/// In every order of answers, with an answer for no request and one for the
/// wrong bytes before each: each request is taken once, its own call is the
/// one decided, and the others stay in their order (`TakeAhead`).
#[test]
fn any_order_of_answers_decides_each_call_once() {
    let orders = [
        [1, 2, 3],
        [1, 3, 2],
        [2, 1, 3],
        [2, 3, 1],
        [3, 1, 2],
        [3, 2, 1],
    ];
    for order in orders {
        let mut engine = started();
        asked_shell(
            &mut engine,
            &["docker build a", "docker build b", "docker build c"],
        );
        let mut left = vec![1, 2, 3];
        for request in order {
            let mut wrong = answer(&engine, request, Answer::Once);
            if let Event::OperatorAnswer { digest, .. } = &mut wrong {
                *digest = "sha256:other".into();
            }
            assert!(engine.step(wrong).is_empty(), "{order:?}: other bytes");
            let none = engine.step(answer(&engine, 9, Answer::Once));
            assert!(none.is_empty(), "{order:?}: no such request");
            let out = engine.step(answer(&engine, request, Answer::Once));
            assert_eq!(closed(&out), [(RequestId(request), Closure::Answered)]);
            assert_eq!(dispatched(&out), [CallId(request)], "{order:?}");
            left.retain(|&open| open != request);
            let waiting: Vec<u64> = engine.waiting().iter().map(|id| id.0).collect();
            assert_eq!(waiting, left, "{order:?}");
        }
    }
}

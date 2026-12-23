//! The demo's pace, its holds and its answers.
use super::pace::HOLD;
use super::*;
use writfold_harness::{bus::Sender, turn::Ended};

/// The reviewer is the last of the three children spawned.
const REVIEWER: AgentId = AgentId(3);

/// Run the session until the reviewer's first call starts (where the
/// terminal demo holds), push `event`, run on, and return every view.
fn with_event_at_the_hold(event: impl FnOnce(AgentId) -> Event) -> Vec<View> {
    let mut session = Session::start(false);
    let mut seen = Vec::new();
    let mut event = Some(event);
    while let Some(views) = session.pump() {
        let held = views
            .iter()
            .any(|view| matches!(view, View::CallStarted { agent, .. } if *agent != AgentId::MAIN));
        seen.extend(views);
        if held && let Some(make) = event.take() {
            session.driver.push(make(REVIEWER));
        }
    }
    seen
}

/// The hold running out is only the operator not acting: the reviewer
/// finishes its turn like any other, it is not "stopped: a result
/// could not be recorded".
#[test]
fn a_hold_that_runs_out_does_not_stop_the_reviewer() {
    let mut session = Session::start(false);
    let mut waiting = VecDeque::new();
    let mut clock = FrameClock::new(16);
    let mut pace = Pace {
        started: Instant::now(),
        next_beat: Duration::ZERO,
        hold: None,
        skipped: Duration::ZERO,
        spent: false,
        ended: 0,
        told_ms: 0,
    };
    let mut held = false;
    for _ in 0..100_000 {
        if pass(&mut session, &mut waiting, &mut clock, &mut pace) {
            break;
        }
        held |= pace.hold.is_some();
        // No waiting in a test: the wall clock jumps past a beat, and
        // past the hold while one is on.
        let jump = if pace.hold.is_some() { HOLD } else { PAUSE };
        pace.started = pace.started.checked_sub(jump).unwrap_or(pace.started);
    }
    assert!(held, "the demo held once, with the reviewer at work");
    let reviewer = session
        .scene
        .agents
        .iter()
        .find(|row| row.agent == REVIEWER);
    let how = reviewer.and_then(|row| row.ended);
    assert_eq!(how, Some(Ended::Settled), "{reviewer:?}");
}

/// The interactive demo's question and command are answered: the ask
/// receipt reads complete, from the request, and its record is not the
/// question's words.
#[test]
fn the_ask_receipt_is_clear_and_names_no_question() {
    let mut session = Session::start(true);
    let mut trailers = Vec::new();
    let mut first = true;
    while let Some(views) = session.pump() {
        for view in &views {
            match view {
                View::Asked {
                    request, question, ..
                } if question.is_some() => {
                    session.driver.push(Event::OperatorChose {
                        request: *request,
                        choice: writfold_harness::question::Choice::Picks(vec![1]),
                    });
                }
                View::Asked {
                    request, detail, ..
                } => {
                    assert!(detail.digest.starts_with("sha256:"), "the host's digest");
                    session.driver.push(Event::OperatorAnswer {
                        request: *request,
                        answer: writfold_harness::event::Answer::Once,
                        words: 0,
                        said: None,
                        folders: false,
                        digest: detail.digest.clone(),
                    });
                }
                View::CallFinished { trailer, .. } => trailers.push(trailer.clone()),
                _ => {}
            }
        }
        first = false;
    }
    assert!(!first);
    let ask = trailers.iter().find(|t| t.contains("operator:ask#"));
    assert!(ask.is_some(), "{trailers:?}");
    let ask = ask.map_or("", String::as_str);
    assert!(ask.contains("coverage=complete"), "{ask}");
    assert!(!ask.contains("Which"), "{ask}");
}

/// After each settled call the session reads again what the policy
/// says is owed: the gate is owed from the first, and is not once the
/// gate was recorded.
#[test]
fn what_is_owed_is_read_again_after_each_settled_call() {
    let mut session = Session::start(false);
    let mut owes = Vec::new();
    while let Some(views) = session.pump() {
        for view in views {
            if let View::Owes { agent, what } = view
                && agent == AgentId::MAIN
            {
                owes.push(what);
            }
        }
    }
    assert_eq!(owes.first(), Some(&Some("kb gate run unit".to_owned())));
    assert_eq!(owes.last(), Some(&None));
}

#[test]
fn mail_to_the_reviewer_is_queued_and_then_delivered() {
    let views = with_event_at_the_hold(|to| Event::OperatorMail {
        to,
        text: "also check TIMEOUT_MS=-1".into(),
    });
    let mail: Vec<&View> = views
        .iter()
        .filter(|view| {
            matches!(
                view,
                View::MailQueued { .. } | View::MailDelivered { .. } | View::MailBounced { .. }
            )
        })
        .collect();
    assert!(
        matches!(
            mail.first(),
            Some(View::MailQueued {
                from: Sender::Operator,
                to: REVIEWER,
                ..
            })
        ),
        "{mail:?}"
    );
    assert!(
        matches!(mail.last(), Some(View::MailDelivered { .. })),
        "{mail:?}"
    );
    assert_eq!(
        mail.len(),
        2,
        "queued, then delivered with its next request: {mail:?}"
    );
}

#[test]
fn a_stopped_reviewer_ends_interrupted_and_the_session_goes_on() {
    let views = with_event_at_the_hold(|agent| Event::Interrupt { agent });
    assert!(views.iter().any(|view| matches!(
        view,
        View::TurnEnded {
            agent: REVIEWER,
            how: Ended::Interrupted
        }
    )));
    assert!(views.iter().any(|view| matches!(
        view,
        View::TurnEnded {
            agent: AgentId::MAIN,
            ..
        }
    )));
}

/// The box waits on the operator while the engine's time stands still; the
/// answer then gets sites with deadlines from the time of the answer, so a
/// long wait does not expire the result's record.
#[test]
fn a_late_answer_is_recorded_not_expired() {
    let mut session = Session::start(true);
    let mut refused = Vec::new();
    let mut answered_at = None;
    while let Some(views) = session.pump() {
        for view in views {
            match view {
                View::Asked {
                    request, question, ..
                } if question.is_some() => {
                    let choice = writfold_harness::question::Choice::Picks(vec![1]);
                    answered(
                        &mut session,
                        Event::OperatorChose { request, choice },
                        60_000,
                    );
                    answered_at = Some(60_000_u64);
                    // The loop's next pass moves time on, behind the answer.
                    session.driver.push_time(60_500);
                }
                View::Asked {
                    request, detail, ..
                } => {
                    let answer = Event::OperatorAnswer {
                        request,
                        answer: writfold_harness::event::Answer::Once,
                        words: 0,
                        said: None,
                        folders: false,
                        digest: detail.digest,
                    };
                    answered(&mut session, answer, 61_000);
                    session.driver.push_time(61_500);
                }
                View::Refused { site, reason, .. } if reason.contains("deadline") => {
                    refused.push(site);
                }
                _ => {}
            }
        }
    }
    assert!(answered_at.is_some());
    assert!(refused.is_empty(), "a site expired: {refused:?}");
}

//! Property and acceptance tests for `Engine::session_presence` (#950, #1604).
use crate::{
    engine::Engine,
    event::{Command, Event, SessionWord, TaskConfig, TaskEvent, TaskView, View},
    id::AgentId,
    site::{Site, Verdict},
    turn::Phase,
};
use writfold_core::native::{
    goal::{Event as GoalEvent, Who},
    task::{How, Sitting},
};

fn consult_pass(engine: &mut Engine, cmds: Vec<Command>) -> Vec<Command> {
    let mut all = Vec::new();
    let mut queue = cmds;
    while !queue.is_empty() {
        let batch = std::mem::take(&mut queue);
        for cmd in batch {
            if let Command::Consult {
                agent,
                consult,
                site:
                    site @ (Site::PromptSubmit | Site::Stop | Site::SessionStart | Site::MailDeliver),
                ..
            } = &cmd
            {
                let more = engine.step(Event::Verdict {
                    agent: *agent,
                    site: *site,
                    consult: *consult,
                    call: None,
                    verdict: Verdict::pass(),
                });
                queue.extend(more);
            }
            all.push(cmd);
        }
    }
    all
}

fn settle_main(engine: &mut Engine) {
    let cmds = engine.step(Event::ModelDone {
        agent: AgentId::MAIN,
    });
    consult_pass(engine, cmds);
}

fn start_task(engine: &mut Engine, id: u64, marked: bool, attended: bool) {
    engine.step(Event::Task(TaskEvent::Start {
        id,
        owner: AgentId::MAIN,
        command: format!("watch-{id}"),
        why: String::new(),
        marked,
        attended,
        started_ms: 100,
    }));
}

fn end_task(engine: &mut Engine, id: u64) -> Vec<Command> {
    let cmds = engine.step(Event::Task(TaskEvent::End {
        id,
        how: How::Exit {
            code: 0,
            whole: true,
        },
        ended_ms: 200,
    }));
    consult_pass(engine, cmds)
}

#[derive(Clone, Copy)]
struct Scenario {
    goal_open: bool,
    goal_left: u64,
    goal_ended: bool,
    wake_on: bool,
    wakes_limit: u32,
    wakes_used: u32,
    stopped_last: bool,
    has_marked: bool,
    has_unmarked: bool,
    attended: bool,
    claim_open: bool,
}

fn build_engine(s: Scenario) -> Engine {
    let (mut engine, _) = Engine::new();
    engine.step(Event::Task(TaskEvent::Configure(TaskConfig {
        on: true,
        session: 4,
        agent: 2,
        hours: 8,
        wake: s.wake_on,
        wakes: s.wakes_limit,
        sitting: Sitting::Terminal,
    })));
    if s.goal_open || s.goal_ended {
        engine.step(Event::Goal {
            who: Who::Operator,
            event: GoalEvent::Set {
                check: Some(1),
                requests: 10,
                stops: 8,
            },
        });
        engine.step(Event::Goal {
            who: Who::Host,
            event: GoalEvent::Settle(s.goal_left),
        });
        if s.claim_open && s.goal_open {
            engine.step(Event::Goal {
                who: Who::Model,
                event: GoalEvent::Claim,
            });
        }
        if s.goal_ended {
            engine.step(Event::Goal {
                who: Who::Operator,
                event: GoalEvent::Finish { reached: false },
            });
        }
    }
    if s.stopped_last {
        let p = engine.step(Event::Prompt {
            agent: AgentId::MAIN,
            text: "go".into(),
            blocks: Vec::new(),
        });
        consult_pass(&mut engine, p);
        let intr = engine.step(Event::Interrupt {
            agent: AgentId::MAIN,
        });
        consult_pass(&mut engine, intr);
    }
    engine.tasks.wakes = s.wakes_used;
    if s.has_unmarked {
        start_task(&mut engine, 1, false, true);
    }
    if s.has_marked {
        start_task(&mut engine, 2, true, s.attended);
    }
    engine
}

/// Property test over generated engine states (#950, #1604):
/// - At most one word holds; plain session with nothing in background has None.
/// - `waiting` holds iff ending a running marked task right now actually starts
///   a turn when fed to the engine itself.
/// - Under an open goal, `idle` never holds.
#[test]
fn presence_word_matches_engine_wake_across_generated_states() {
    let mut seed = 0x517c_c1b7_2722_0a95_u64;
    for _ in 0..400 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        let bit = |k: u32| ((seed >> k) & 1) == 1;
        let goal_open = bit(0);
        let scen = Scenario {
            goal_open,
            goal_left: if bit(1) { 5 } else { 0 },
            goal_ended: !goal_open && bit(2),
            wake_on: bit(3),
            wakes_limit: if bit(4) { 3 } else { 0 },
            wakes_used: ((seed >> 5) & 3) as u32,
            stopped_last: bit(7),
            has_marked: bit(8),
            has_unmarked: bit(9),
            attended: bit(10),
            claim_open: bit(11),
        };
        let engine = build_engine(scen);
        let presence = engine.session_presence();
        if scen.goal_open {
            assert_ne!(
                presence.word,
                Some(SessionWord::Idle),
                "open goal never says idle"
            );
            assert!(presence.word.is_some());
        } else if !scen.has_marked && !scen.has_unmarked {
            assert_eq!(presence.word, None);
        }
        if scen.has_marked && presence.word != Some(SessionWord::Asking) {
            let mut probe = build_engine(scen);
            end_task(&mut probe, 2);
            let started_turn = probe.phase(AgentId::MAIN) != Some(Phase::Idle);
            assert_eq!(
                presence.word == Some(SessionWord::Waiting),
                started_turn,
                "waiting iff ending marked task starts a turn: {presence:?}"
            );
            if !started_turn {
                assert_eq!(presence.word, Some(SessionWord::Held));
                assert!(!presence.phrase.is_empty());
            }
        }
    }
}

fn open_goal_engine() -> Engine {
    let (mut engine, _) = Engine::new();
    engine.step(Event::Task(TaskEvent::Configure(TaskConfig {
        on: true,
        session: 4,
        agent: 2,
        hours: 8,
        wake: true,
        wakes: 1,
        sitting: Sitting::Terminal,
    })));
    engine.step(Event::Goal {
        who: Who::Operator,
        event: GoalEvent::Set {
            check: Some(1),
            requests: 20,
            stops: 8,
        },
    });
    engine
}

/// `#1604` acceptance: goal with `[tasks] wakes = 1` wakes 3 times without
/// counting against `[tasks] wakes`, and typing grace holds wake until pause.
#[test]
fn goal_wakes_and_typing_grace() {
    let mut engine = open_goal_engine();
    let p = engine.session_presence();
    assert_eq!(
        (p.word, p.phrase.as_str()),
        (Some(SessionWord::Held), "opened again")
    );

    for id in 1..=3_u64 {
        start_task(&mut engine, id, true, false);
        assert_eq!(engine.session_presence().word, Some(SessionWord::Waiting));
        let cmds = end_task(&mut engine, id);
        assert!(
            cmds.iter().any(|c| matches!(
                c,
                Command::Show(View::Task(TaskView::Woken { wake_num: None, .. }))
            )),
            "goal wake {id} is not counted against [tasks] wakes"
        );
        settle_main(&mut engine);
    }

    start_task(&mut engine, 4, true, false);
    engine.step(Event::Task(TaskEvent::Typing(true)));
    let cmds = end_task(&mut engine, 4);
    assert!(
        !cmds
            .iter()
            .any(|c| matches!(c, Command::Show(View::Task(TaskView::Woken { .. }))))
    );
    let while_typing = engine.session_presence();
    assert_eq!(while_typing.word, Some(SessionWord::Waiting));
    assert_eq!(while_typing.phrase, "goes on when you pause or send");
    let wake_cmds = engine.step(Event::Task(TaskEvent::Typing(false)));
    assert!(
        wake_cmds
            .iter()
            .any(|c| matches!(c, Command::Show(View::Task(TaskView::Woken { .. }))))
    );
}

/// `#1604` acceptance: Esc -> `held` (`stopped by you`), spent -> `out of requests`,
/// unanswered claim -> `asking`, `/goal drop` blocks wake until next prompt.
#[test]
fn goal_hold_reasons_on_stop_spent_claim_and_drop() {
    let mut engine = open_goal_engine();
    start_task(&mut engine, 1, true, false);
    end_task(&mut engine, 1);

    let intr = engine.step(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    consult_pass(&mut engine, intr);
    let held = engine.session_presence();
    assert_eq!(
        (held.word, held.phrase.as_str()),
        (Some(SessionWord::Held), "stopped by you")
    );
    start_task(&mut engine, 2, true, false);
    assert!(
        !end_task(&mut engine, 2)
            .iter()
            .any(|c| matches!(c, Command::Show(View::Task(TaskView::Woken { .. }))))
    );

    let p_cmds = engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "continue".into(),
        blocks: Vec::new(),
    });
    consult_pass(&mut engine, p_cmds);
    settle_main(&mut engine);
    engine.step(Event::Goal {
        who: Who::Host,
        event: GoalEvent::Settle(0),
    });
    let spent = engine.session_presence();
    assert_eq!(
        (spent.word, spent.phrase.as_str()),
        (Some(SessionWord::Held), "out of requests")
    );
    start_task(&mut engine, 3, true, false);
    assert!(!engine.waiting_can_wake());
    assert!(
        !end_task(&mut engine, 3)
            .iter()
            .any(|c| matches!(c, Command::Show(View::Task(TaskView::Woken { .. }))))
    );

    engine.step(Event::Goal {
        who: Who::Operator,
        event: GoalEvent::More(5),
    });
    engine.step(Event::Goal {
        who: Who::Model,
        event: GoalEvent::Claim,
    });
    assert_eq!(engine.session_presence().word, Some(SessionWord::Asking));
    start_task(&mut engine, 4, true, false);
    assert!(
        !end_task(&mut engine, 4)
            .iter()
            .any(|c| matches!(c, Command::Show(View::Task(TaskView::Woken { .. }))))
    );

    engine.step(Event::Goal {
        who: Who::Operator,
        event: GoalEvent::Finish { reached: false },
    });
    start_task(&mut engine, 5, true, true);
    assert!(
        !end_task(&mut engine, 5)
            .iter()
            .any(|c| matches!(c, Command::Show(View::Task(TaskView::Woken { .. }))))
    );
    assert_eq!(engine.session_presence().word, Some(SessionWord::Held));
}

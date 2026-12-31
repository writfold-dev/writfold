use super::*;
use crate::event::{Event, Released};
use crate::site::{Site, Verdict};
use writfold_core::native::authority::{Act, At, Effect};
use writfold_core::native::goal::{Event as GoalEvent, Who};

fn pass_open(engine: &mut Engine, cmds: Vec<Command>) -> Vec<Command> {
    let mut out = Vec::new();
    let mut pending = cmds;
    while !pending.is_empty() {
        let batch = std::mem::take(&mut pending);
        for cmd in batch {
            match cmd {
                Command::Consult {
                    agent,
                    site: site @ (Site::PromptSubmit | Site::MailDeliver),
                    consult,
                    ..
                } => {
                    let next = engine.step(Event::Verdict {
                        agent,
                        site,
                        consult,
                        call: None,
                        verdict: Verdict::pass(),
                    });
                    pending.extend(next);
                }
                other => out.push(other),
            }
        }
    }
    out
}

fn settle_turn(engine: &mut Engine) {
    let cmds = engine.step(Event::ModelDone {
        agent: AgentId::MAIN,
    });
    for cmd in cmds {
        if let Command::Consult {
            agent,
            site: Site::Stop,
            consult,
            ..
        } = cmd
        {
            engine.step(Event::Verdict {
                agent,
                site: Site::Stop,
                consult,
                call: None,
                verdict: Verdict::pass(),
            });
        }
    }
}

fn started_engine() -> Engine {
    let (mut engine, _) = Engine::new();
    engine.step(Event::Task(TaskEvent::Configure(TaskConfig {
        on: true,
        session: 4,
        agent: 2,
        hours: 8,
        wake: true,
        wakes: 3,
        sitting: writfold_core::native::task::Sitting::Terminal,
    })));
    engine
}

fn start_watch(engine: &mut Engine, id: u64, attended: bool, why: &str) {
    engine.step(Event::Task(TaskEvent::Start {
        id,
        owner: AgentId::MAIN,
        command: format!("watch {id}"),
        why: why.into(),
        marked: true,
        attended,
        started_ms: id * 10,
    }));
}

fn end_ok(engine: &mut Engine, id: u64) -> Vec<Command> {
    engine.step(Event::Task(TaskEvent::End {
        id,
        how: How::Exit {
            code: 0,
            whole: true,
        },
        ended_ms: 100 + id,
    }))
}

#[test]
fn task_start_may_takes_cover_and_resume_delegate_to_core() {
    let mut engine = started_engine();
    let held = [
        Effect {
            act: Act::Run,
            at: At::Tree,
            name: Vec::new(),
            call: 1,
        },
        Effect {
            act: Act::Write,
            at: At::Tree,
            name: Vec::new(),
            call: 1,
        },
    ];
    let launch = engine.task_start_check(AgentId::MAIN, &held, None, Fact::Met, &[10, 20]);
    assert_eq!(
        launch,
        Launch::Started {
            id: 1,
            contained: true,
            writable: vec![10, 20],
            network: false,
        }
    );
    start_watch(&mut engine, 1, true, "watch tests");
    assert!(engine.task_may(AgentId::MAIN, 1));
    assert!(!engine.task_may(AgentId(2), 1));
    assert!(engine.task_takes(1));
    assert_eq!(engine.task_cover(1, Cover::Whole), Cover::Unknown);
    assert!(engine.waiting_can_wake());

    engine.step(Event::Resumed);
    assert!(!engine.task_takes(1));
    assert_eq!(engine.task_cover(1, Cover::Whole), Cover::Whole);
    assert_eq!(engine.task_entries()[0].task.state, State::Ended(How::Lost));
}

#[test]
fn attended_waits_are_free_and_unattended_chain_stops_after_three_wakes() {
    let mut engine = started_engine();
    for id in 1..=4 {
        start_watch(&mut engine, id, true, "attended");
    }
    for id in 1..=4 {
        let cmds = end_ok(&mut engine, id);
        assert!(cmds.iter().any(|c| matches!(
            c,
            Command::Show(View::Task(TaskView::Woken { wake_num: None, .. }))
        )));
        let req = pass_open(&mut engine, cmds);
        assert!(req.iter().any(|c| matches!(c, Command::Request { .. })));
        settle_turn(&mut engine);
    }
    assert_eq!(engine.task_wakes_used(), 0);

    for idx in 1..=4_u64 {
        let id = 10 + idx;
        start_watch(&mut engine, id, false, "chained");
        let cmds = end_ok(&mut engine, id);
        if idx <= 3 {
            assert!(cmds.iter().any(|c| matches!(
                c,
                Command::Show(View::Task(TaskView::Woken { wake_num: Some(n), .. }))
                if *n == u32::try_from(idx).unwrap_or(0)
            )));
            pass_open(&mut engine, cmds);
            settle_turn(&mut engine);
        } else {
            assert!(
                !cmds
                    .iter()
                    .any(|c| matches!(c, Command::Show(View::Task(TaskView::Woken { .. }))))
            );
            assert!(cmds.iter().any(|c| matches!(
                c,
                Command::Show(View::Task(TaskView::Held { wakes: 3, limit: 3 }))
            )));
        }
    }
    assert_eq!(engine.task_wakes_used(), 3);
}

#[test]
fn wake_then_prompt_delivers_note_once() {
    let mut engine = started_engine();
    start_watch(&mut engine, 1, true, "wait for CI");
    let wake_cmds = end_ok(&mut engine, 1);
    let prompt_cmds = engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "next step".into(),
        blocks: Vec::new(),
    });
    assert!(
        !prompt_cmds
            .iter()
            .any(|c| matches!(c, Command::Request { .. }))
    );
    let req = pass_open(&mut engine, wake_cmds);
    let notes: usize = req
        .iter()
        .filter_map(|c| match c {
            Command::Request { released, .. } => Some(
                released
                    .iter()
                    .filter(|r| matches!(r, Released::Note { source, text } if source == "task" && text.contains("wait for CI")))
                    .count(),
            ),
            _ => None,
        })
        .sum();
    assert_eq!(notes, 1, "wake request carries the task note once");
}

#[test]
fn prompt_then_wake_delivers_prompt_and_note_once_each() {
    let mut engine = started_engine();
    start_watch(&mut engine, 1, true, "wait for CI");
    let p_cmds = engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "check status".into(),
        blocks: Vec::new(),
    });
    let end_cmds = end_ok(&mut engine, 1);
    assert!(
        !end_cmds
            .iter()
            .any(|c| matches!(c, Command::Show(View::Task(TaskView::Woken { .. }))))
    );
    let req = pass_open(&mut engine, p_cmds);
    let (mut prompts, mut notes) = (0_usize, 0_usize);
    for cmd in &req {
        if let Command::Request { released, .. } = cmd {
            for item in released {
                match item {
                    Released::Prompt { text, .. } if text == "check status" => prompts += 1,
                    Released::Note { source, text }
                        if source == "task" && text.contains("wait for CI") =>
                    {
                        notes += 1;
                    }
                    _ => {}
                }
            }
        }
    }
    assert_eq!((prompts, notes), (1, 1));
}

#[test]
fn esc_leaves_main_tasks_running_and_suppresses_wake_and_goal_waits_unlimited() {
    let mut engine = started_engine();
    start_watch(&mut engine, 1, true, "ci");
    let p = engine.step(Event::Prompt {
        agent: AgentId::MAIN,
        text: "work".into(),
        blocks: Vec::new(),
    });
    pass_open(&mut engine, p);
    engine.step(Event::Interrupt {
        agent: AgentId::MAIN,
    });
    assert!(engine.task_takes(1));
    assert!(!engine.waiting_can_wake());
    let end = end_ok(&mut engine, 1);
    assert!(
        !end.iter()
            .any(|c| matches!(c, Command::Show(View::Task(TaskView::Woken { .. }))))
    );

    let mut ge = started_engine();
    ge.step(Event::Task(TaskEvent::Configure(TaskConfig {
        on: true,
        wakes: 1,
        ..TaskConfig::default()
    })));
    ge.step(Event::Goal {
        who: Who::Operator,
        event: GoalEvent::Set {
            check: Some(99),
            requests: 20,
            stops: 4,
        },
    });
    for id in 1..=3 {
        start_watch(&mut ge, id, false, "wait");
        let cmds = end_ok(&mut ge, id);
        assert!(
            cmds.iter()
                .any(|c| matches!(c, Command::Show(View::Task(TaskView::Woken { .. }))))
        );
        pass_open(&mut ge, cmds);
        settle_turn(&mut ge);
    }
    assert_eq!(ge.task_wakes_used(), 0);
}

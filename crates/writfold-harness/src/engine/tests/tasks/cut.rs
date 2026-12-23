//! What is left of a running task at a context cut and after a resume
//! (#989).
use super::told::{Waiting, waiting};
use super::*;
use crate::event::{Cut, Digest, Used, View, Weight};

const MAIN: AgentId = AgentId::MAIN;

/// Start task 2, which runs on, and end the turn.
fn serving(network: bool, ignored: &[&str]) -> Waiting {
    let mut at = waiting();
    let mut run = run_call(Kind::Shell, &mut Rng(1));
    run.args = match (network, ignored.is_empty()) {
        (true, _) => r#"{"background":true,"network":true}"#,
        (false, false) => r#"{"background":true,"write":true}"#,
        (false, true) => r#"{"background":true}"#,
    }
    .into();
    run.subject = "npm run dev".into();
    let call = at.calls(vec![run])[0];
    at.fact(TaskFact::Start {
        call,
        contained: true,
        ignored: ignored.iter().map(|folder| (*folder).to_owned()).collect(),
        bounds: Bounds::default(),
    });
    // A call that asks more than its standing waits for the operator.
    if at.engine.tasks().len() == 2 {
        at.returned(call);
    }
    at.send(Event::ModelDone { agent: MAIN });
    at.pass();
    at
}

/// Cut the context, and the commands the answer to `post-compact` made.
fn cut(at: &mut Waiting) -> Vec<Command> {
    at.send(Event::Compact { asked: None });
    let weight = Some(Weight {
        dropped: 5,
        keep: 8,
    });
    at.send(Event::Weighed {
        agent: MAIN,
        weight,
    });
    at.pass();
    at.send(Event::Digested {
        agent: MAIN,
        digest: Digest {
            text: Ok("what was done".into()),
            used: Some(Used::of(50)),
        },
    });
    at.pass()
}

#[test]
fn a_cut_puts_back_the_tasks_that_run_with_their_commands() {
    let mut at = serving(false, &[]);
    let answered = cut(&mut at);
    let owed = answered.iter().find_map(|command| match command {
        Command::Cut { owed, .. } => Some(*owed),
        _ => None,
    });
    let out = at.send(Event::Cut {
        agent: MAIN,
        cut: Cut::Done {
            dropped: 5,
            kept: 8,
            prompts: 1,
        },
    });
    let put = out.iter().find_map(|command| match command {
        Command::Show(View::Injected { source, text, .. }) if source == "tasks" => Some(text),
        _ => None,
    });
    let text = put.map(String::as_str).unwrap_or_default();
    assert!(
        text.starts_with("task 2 is running: npm run dev · "),
        "{out:?}"
    );
    assert!(
        !text.contains("task 1"),
        "an ended task is not running: {text}"
    );
    assert_eq!(owed, Some(text.len()), "the room for it is counted");
}

#[test]
fn a_lost_task_is_uncertain_when_it_could_write_or_reach_the_network() {
    for (network, ignored, counted) in [
        (false, &[][..], false),
        (true, &[][..], true),
        (false, &["target"][..], true),
    ] {
        let mut at = serving(network, ignored);
        assert_eq!(at.engine.running_tasks(MAIN), [2], "{network} {ignored:?}");
        let mut lost = Vec::new();
        for event in crate::replay::close(&at.engine) {
            lost.extend(at.send(event));
        }
        let lost: Vec<String> = (lost.into_iter())
            .filter_map(|command| match command {
                Command::Show(View::Lost { head, .. }) => Some(head),
                _ => None,
            })
            .collect();
        let want: &[&str] = if counted {
            &["task 2: npm run dev"]
        } else {
            &[]
        };
        assert_eq!(lost, want, "{network} {ignored:?}");
    }
}

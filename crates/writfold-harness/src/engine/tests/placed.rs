//! A spawn says where its child ran and what it was granted, a child's
//! refusals name no command of the operator, and one that cannot write is
//! told to stop (#1585).
use super::*;
use crate::{
    event::{Mode, Released},
    mock::{Canned, MemoryJournal, MockPolicy, MockTools},
    port::{Model, ModelStep},
};

/// A main model that starts one child, and a child that asks for three
/// edits it has no right to, then ends.
#[derive(Default)]
struct Writer {
    main: u64,
    child: u64,
    refusals: Vec<(String, Option<String>)>,
    report: String,
}

fn call(tool: &str, kind: Kind, subject: &str, args: &str) -> ModelStep {
    ModelStep::Call {
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args: args.into(),
    }
}

impl Model for Writer {
    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
        for one in released {
            match one {
                Released::Refusal { reason, fix, .. } => {
                    self.refusals.push((reason.clone(), fix.clone()));
                }
                Released::Result { outcome, .. } if agent == AgentId::MAIN => {
                    self.report.clone_from(&outcome.text);
                }
                _ => {}
            }
        }
        if agent == AgentId::MAIN {
            self.main += 1;
            return match self.main {
                1 => vec![call(
                    "spawn",
                    Kind::Spawn,
                    "one",
                    r#"{"task":"write","requests":9}"#,
                )],
                _ => vec![ModelStep::Text("done".into()), ModelStep::Done],
            };
        }
        self.child += 1;
        match self.child {
            1..=3 => vec![call("edit", Kind::Write, "a.txt", "")],
            _ => vec![ModelStep::Text("read".into()), ModelStep::Done],
        }
    }
}

fn run() -> Writer {
    let (mut engine, _) = Engine::new();
    let (mut model, mut policy) = (Writer::default(), MockPolicy::default());
    let tools = MockTools {
        tools: vec![Canned {
            name: "edit",
            kind: Kind::Write,
            replies: Vec::new(),
        }],
    };
    let mut journal = MemoryJournal::default();
    let mut driver = Driver::default();
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: Some(&mut journal),
    };
    driver.settle(&mut engine, &mut ports, 10_000);
    model
}

#[test]
fn a_childs_report_says_where_it_ran_and_its_second_refused_write_says_to_stop() {
    let model = run();
    assert!(
        model
            .report
            .contains("\nran in the sandbox · requests 4 of 9\n# agent=one "),
        "{}",
        model.report
    );
    let stop = "every write so far was refused: end, and report what you need";
    let said: Vec<bool> = (model.refusals.iter())
        .map(|(_, fix)| fix.as_deref() == Some(stop))
        .collect();
    assert_eq!(said, [false, true, false], "{:?}", model.refusals);
}

#[test]
fn a_child_with_every_right_in_open_ran_as_you_do() {
    let mut engine = super::batch::started();
    let child = super::children::spawned(&mut engine, AgentId::MAIN, crate::id::CallId(1));
    engine.mode = Some(Mode::Open);
    assert!(engine.placed(child).starts_with("ran in the sandbox · "));
    if let Some(state) = engine.agents.get_mut(&child) {
        state.lacks.clear();
    }
    engine.writer = Some(child);
    assert!(engine.placed(child).starts_with("ran as you do · "));
    engine.mode = Some(Mode::Auto);
    assert!(engine.placed(child).starts_with("ran in the sandbox · "));
}

/// Whether `text` names a command of the operator's screen.
fn slash(text: &str) -> bool {
    (text.split([' ', '`', '(']))
        .any(|word| word.len() > 1 && word.starts_with('/') && !word[1..].contains('/'))
}

#[test]
fn no_refusal_a_child_can_get_names_a_command_of_the_operators_screen() {
    let kinds = [
        Kind::Read,
        Kind::Write,
        Kind::Shell,
        Kind::Kb,
        Kind::Web,
        Kind::Commit,
        Kind::Publish,
        Kind::Deliver,
        Kind::Worktree,
        Kind::Spawn,
        Kind::Ask,
    ];
    let mut refused = 0;
    for mode in [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open] {
        for no_operator in [false, true] {
            for kind in kinds {
                let mut engine = super::batch::started();
                let child =
                    super::children::spawned(&mut engine, AgentId::MAIN, crate::id::CallId(1));
                engine.mode = Some(mode);
                engine.no_operator = no_operator;
                let out =
                    super::lent::judged(&mut engine, child, super::batch::want("t", kind, "a"));
                let text = format!("{out:?}");
                if let Some(at) = text.find("Refused") {
                    refused += 1;
                    assert!(!slash(&text[at..]), "{mode:?} {kind:?}: {text}");
                }
            }
        }
    }
    assert!(refused > 0, "no call was refused");
}

use super::*;
use crate::{
    id::AgentId,
    mock::{MockPolicy, ScriptedModel},
    port::{ModelStep, Tools},
    tool::{Coverage, Kind, Receipt, Status},
    wants::{Places, Wants},
};
use std::sync::{Mutex, mpsc::RecvTimeoutError};

/// Prints one row, and returns only when it was told that both the row and
/// the operator's message were seen.
struct Slow(Mutex<mpsc::Receiver<()>>);

impl Tool for Slow {
    fn name(&self) -> &'static str {
        "run"
    }

    fn kind(&self) -> Kind {
        Kind::Shell
    }

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(Wants::one(crate::wants::Act::Run))
    }

    fn run(
        &self,
        _call: &Call,
        _: &crate::claim::Claims<'_>,
        progress: &mut dyn FnMut(&str),
    ) -> Outcome {
        progress("building\n");
        let told = (self.0.lock().ok()).map(|told| told.recv_timeout(Duration::from_secs(20)));
        let ok = matches!(told, Some(Ok(()) | Err(RecvTimeoutError::Disconnected)));
        Outcome {
            did: Vec::new(),
            status: if ok { Status::Ok } else { Status::Error },
            text: "building\n".into(),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        }
    }
}

impl Tools for Slow {
    fn find(&self, _name: &str) -> Option<&dyn Tool> {
        Some(self)
    }
}

#[test]
fn a_calls_rows_and_the_operators_words_are_seen_while_it_runs() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    let call = ModelStep::Call {
        tool: "run".into(),
        kind: Kind::Shell,
        subject: "make".into(),
        args: String::new(),
    };
    model.script(AgentId::MAIN, vec![vec![call], Vec::new()]);
    let (go, told) = mpsc::channel();
    let tools = Slow(Mutex::new(told));
    let mut policy = MockPolicy::default();
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let mut driver = Driver::default();
    let prompt = |text: &str| Event::Prompt {
        agent: AgentId::MAIN,
        text: text.into(),
    };
    driver.push(prompt("go"));
    // The operator types once the first row is on the screen.
    let (printed, typed) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let mut finished = None;
    for _ in 0..200 {
        let mut heard =
            |_| (printed.get() && !typed.replace(printed.get())).then(|| prompt("and the docs"));
        let mut show = |views: Vec<View>| {
            for view in &views {
                match view {
                    View::CallOutput { .. } => printed.set(true),
                    View::Waiting { texts } if texts.len() == 1 => {
                        go.send(()).ok();
                    }
                    _ => {}
                }
            }
        };
        let mut aside = Aside {
            heard: &mut heard,
            show: &mut show,
        };
        let Some(views) = driver.pump_beside(&mut engine, &mut ports, Some(&mut aside)) else {
            break;
        };
        for view in views {
            if let View::CallFinished { status, .. } = view {
                finished = Some(status);
            }
        }
    }
    assert!(printed.get() && typed.get());
    assert_eq!(
        finished,
        Some(Status::Ok),
        "it returned after both were seen"
    );
}

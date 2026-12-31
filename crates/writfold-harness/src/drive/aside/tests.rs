use super::*;
use crate::{
    drive::Ports,
    event::Mode,
    id::AgentId,
    mock::{MockPolicy, ScriptedModel},
    port::{ModelStep, Tools},
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool},
    wants::{Places, Wants},
};
use std::sync::{
    Arc, Mutex,
    mpsc::{self, RecvTimeoutError},
};
use std::time::Duration;

/// The edge's channel: what wakes it, and its blocking wait.
fn bell() -> (crate::drive::flights::Wake, mpsc::Receiver<()>) {
    let (ring, rung) = mpsc::channel();
    let wake: crate::drive::flights::Wake = Arc::new(move || {
        ring.send(()).ok();
    });
    (wake, rung)
}

fn waited(rung: &mpsc::Receiver<()>) -> Heard {
    rung.recv_timeout(Duration::from_secs(20)).ok();
    Heard::Woken
}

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
            pictures: Vec::new(),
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
        blocks: Vec::new(),
    };
    driver.push(prompt("go"));
    // The operator types once the first row is on the screen.
    let (printed, typed) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let mut finished = None;
    for _ in 0..200 {
        let (wake, rung) = bell();
        let mut heard = |_| match printed.get() && !typed.replace(printed.get()) {
            true => Heard::Event(prompt("and the docs")),
            false => waited(&rung),
        };
        let mut show = |views: Vec<View>| {
            for view in &views {
                match view {
                    View::CallOutput { .. } => printed.set(true),
                    View::Waiting { texts, .. } if texts.len() == 1 => {
                        go.send(()).ok();
                    }
                    _ => {}
                }
            }
        };
        let mut aside = Aside {
            heard: &mut heard,
            show: &mut show,
            wake,
            now: &mut || 0,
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

/// A call that runs until the operator has seen the mode change, and says
/// whether the host had been told of it by then.
struct Moded {
    seen: Mutex<mpsc::Receiver<()>>,
    told: Mutex<Vec<Mode>>,
}

impl Tool for Moded {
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
        let seen =
            (self.seen.lock().ok()).map(|seen| seen.recv_timeout(Duration::from_secs(20)).is_ok());
        let last = (self.told.lock().ok()).and_then(|told| told.last().copied());
        let ok = seen == Some(true) && last == Some(Mode::Auto);
        Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: if ok { Status::Ok } else { Status::Error },
            text: format!("host in {last:?}"),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        }
    }
}

impl Tools for Moded {
    fn find(&self, _name: &str) -> Option<&dyn Tool> {
        Some(self)
    }

    fn mode(&self, shown: &crate::event::ModeShown) {
        if let Ok(mut told) = self.told.lock() {
            told.push(shown.mode);
        }
    }
}

#[test]
fn a_mode_changed_while_a_call_runs_reaches_the_host_then() {
    let (mut engine, _) = Engine::new();
    let mut model = ScriptedModel::default();
    let call = ModelStep::Call {
        tool: "run".into(),
        kind: Kind::Shell,
        subject: "make".into(),
        args: String::new(),
    };
    model.script(AgentId::MAIN, vec![vec![call], Vec::new()]);
    let (saw, seen) = mpsc::channel();
    let tools = Moded {
        seen: Mutex::new(seen),
        told: Mutex::default(),
    };
    let mut policy = MockPolicy::default();
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &tools,
        journal: None,
    };
    let mut driver = Driver::default();
    driver.push(Event::AllowOpen { keep: false });
    driver.push(Event::Mode(Mode::Open));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "go".into(),
        blocks: Vec::new(),
    });
    let (printed, typed) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
    let mut finished = None;
    for _ in 0..200 {
        let (wake, rung) = bell();
        let mut heard = |_| match printed.get() && !typed.replace(printed.get()) {
            true => Heard::Event(Event::Mode(Mode::Auto)),
            false => waited(&rung),
        };
        let mut show = |views: Vec<View>| {
            for view in &views {
                match view {
                    View::CallOutput { .. } => printed.set(true),
                    View::Mode(shown) if shown.mode == Mode::Auto => {
                        saw.send(()).ok();
                    }
                    _ => {}
                }
            }
        };
        let mut aside = Aside {
            heard: &mut heard,
            show: &mut show,
            wake,
            now: &mut || 0,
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
    assert_eq!(finished, Some(Status::Ok));
}

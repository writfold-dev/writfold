//! Shared deterministic harness scaffolding for fleet counted gates (#1843).
use std::collections::{BTreeMap, VecDeque};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;
use writfold_harness::{
    claim::Claims,
    event::Released,
    id::AgentId,
    port::{Flight, Grown, Landed, Model, ModelStep, Tools},
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool},
    wants::{Act, Places, Wants},
};

/// Safety timeout so a broken driver fails fast instead of hanging CI.
pub const GIVE_UP: Duration = Duration::from_secs(3);

/// Order log synchronized across threads without sleep or wall-clock checks.
#[derive(Default)]
pub struct Log {
    seen: Mutex<Vec<String>>,
    grew: Condvar,
}

impl Log {
    pub fn say(&self, what: impl Into<String>) {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.push(what.into());
        self.grew.notify_all();
    }

    pub fn wait(&self, what: &str) {
        let seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        let missing = |seen: &mut Vec<String>| !seen.iter().any(|row| row == what);
        drop(self.grew.wait_timeout_while(seen, GIVE_UP, missing));
    }

    pub fn rows(&self) -> Vec<String> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn at(&self, what: &str) -> Option<usize> {
        self.rows().iter().position(|row| row == what)
    }
}

pub fn before(log: &Log, first: &str, then: &str) -> bool {
    matches!((log.at(first), log.at(then)), (Some(a), Some(b)) if a < b)
}

pub type Answer = (Option<&'static str>, Vec<ModelStep>);

#[derive(Default)]
pub struct GateModel {
    pub log: Arc<Log>,
    pub scripts: BTreeMap<AgentId, VecDeque<Answer>>,
    pub asked: BTreeMap<AgentId, usize>,
    pub received_results: BTreeMap<AgentId, usize>,
}

impl Model for GateModel {
    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
        match self.start(agent, released) {
            Flight::Here(steps) => steps,
            Flight::Away(perform) => self.land(agent, perform()),
        }
    }

    fn perform(&mut self, job: Box<dyn FnOnce() + Send>) {
        std::thread::spawn(job);
    }

    fn start(&mut self, agent: AgentId, released: &[Released]) -> Flight {
        let results = released
            .iter()
            .filter(|r| matches!(r, Released::Result { .. }))
            .count();
        *self.received_results.entry(agent).or_default() += results;
        let number = self.asked.entry(agent).or_default();
        *number += 1;
        let name = format!("{}#{number}", agent.0);
        let script = self.scripts.get_mut(&agent).and_then(VecDeque::pop_front);
        let (after, steps) = script.unwrap_or((None, vec![ModelStep::Done]));
        self.log.say(format!("sent {name}"));
        let log = self.log.clone();
        Flight::Away(Box::new(move || {
            if let Some(what) = after {
                log.wait(what);
            }
            log.say(format!("answered {name}"));
            Landed::Steps(steps)
        }))
    }

    fn land(&mut self, agent: AgentId, landed: Landed) -> Vec<ModelStep> {
        self.log.say(format!("landed {}", agent.0));
        match landed {
            Landed::Steps(steps) => steps,
            Landed::Wire(_) => vec![ModelStep::Failed("unexpected wire".into())],
        }
    }
}

pub struct GateTool {
    pub name: &'static str,
    pub kind: Kind,
    pub after: Option<&'static str>,
    pub log: Arc<Log>,
    pub started: Arc<AtomicUsize>,
}

impl Tool for GateTool {
    fn name(&self) -> &'static str {
        self.name
    }

    fn kind(&self) -> Kind {
        self.kind
    }

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        let act = match self.kind {
            Kind::Shell => Act::Run,
            _ => Act::Read,
        };
        Ok(Wants::one(act))
    }

    fn run(&self, call: &Call, _: &Claims<'_>, _: &mut dyn FnMut(&str)) -> Outcome {
        let n = self.started.fetch_add(1, Ordering::SeqCst) + 1;
        self.log.say(format!("{}#{n} starts", self.name));
        if let Some(what) = self.after {
            self.log.wait(what);
        }
        self.log.say(format!("{}#{n} ends", self.name));
        Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: format!("ok: {}", call.subject),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        }
    }
}

pub struct GateTools {
    pub run: GateTool,
    pub read: GateTool,
    pub grows: Arc<AtomicUsize>,
}

impl Tools for GateTools {
    fn find(&self, name: &str) -> Option<&dyn Tool> {
        match name {
            "run" => Some(&self.run),
            "read" => Some(&self.read),
            _ => None,
        }
    }

    fn grow(&self, _agent: AgentId, _number: u64) -> Grown {
        self.grows.fetch_add(1, Ordering::SeqCst);
        Grown::default()
    }
}

pub fn call(tool: &str, kind: Kind, subject: &str, args: &str) -> ModelStep {
    ModelStep::Call {
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args: args.into(),
    }
}

pub fn done_steps(mut steps: Vec<ModelStep>) -> Vec<ModelStep> {
    steps.push(ModelStep::Done);
    steps
}

pub fn make_tools(log: &Arc<Log>, hold_run: Option<&'static str>) -> GateTools {
    GateTools {
        run: GateTool {
            name: "run",
            kind: Kind::Shell,
            after: hold_run,
            log: log.clone(),
            started: Arc::default(),
        },
        read: GateTool {
            name: "read",
            kind: Kind::Read,
            after: None,
            log: log.clone(),
            started: Arc::default(),
        },
        grows: Arc::default(),
    }
}

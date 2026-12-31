//! Shared barrier, scripted model, and mock tools for `#919` concurrency tests.
use std::collections::{BTreeMap, VecDeque};
use std::sync::{
    Arc, Condvar, Mutex, PoisonError,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};
use std::time::Duration;
use writfold_harness::{
    claim::Claims,
    event::{Command, Released, View},
    id::{AgentId, CallId},
    port::{Flight, Model, ModelStep, ToolPost, Tools},
    tool::{Allowed, Call, Coverage, Kind, Outcome, Receipt, Status, Tool},
    wants::{Act, Places, Wants},
};

pub(super) const GIVE_UP: Duration = Duration::from_secs(5);

#[derive(Default)]
pub(super) struct Gate {
    open: Mutex<bool>,
    cv: Condvar,
}

impl Gate {
    pub(super) fn open(&self) {
        let mut guard = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        *guard = true;
        self.cv.notify_all();
    }

    pub(super) fn wait(&self) -> bool {
        let guard = self.open.lock().unwrap_or_else(PoisonError::into_inner);
        let (guard, _) = self
            .cv
            .wait_timeout_while(guard, GIVE_UP, |open| !*open)
            .unwrap_or_else(PoisonError::into_inner);
        *guard
    }
}

#[derive(Default)]
pub(super) struct ConcurrentModel {
    pub scripts: BTreeMap<AgentId, VecDeque<Vec<ModelStep>>>,
    pub received_mail: Arc<Mutex<Vec<(AgentId, String)>>>,
}

impl Model for ConcurrentModel {
    fn next(&mut self, agent: AgentId, released: &[Released]) -> Vec<ModelStep> {
        for item in released {
            if let Released::Mail { text, .. } = item {
                self.received_mail
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push((agent, text.clone()));
            }
        }
        self.scripts
            .get_mut(&agent)
            .and_then(VecDeque::pop_front)
            .unwrap_or_else(|| vec![ModelStep::Done])
    }

    fn start(&mut self, agent: AgentId, released: &[Released]) -> Flight {
        Flight::Here(self.next(agent, released))
    }
}

pub(super) struct ReadTool {
    pub finished: Arc<AtomicUsize>,
}

impl Tool for ReadTool {
    fn name(&self) -> &'static str {
        "read"
    }

    fn kind(&self) -> Kind {
        Kind::Read
    }

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(Wants::one(Act::Read))
    }

    fn run(&self, call: &Call, _: &Claims<'_>, progress: &mut dyn FnMut(&str)) -> Outcome {
        progress(&format!("reading {}\n", call.subject));
        self.finished.fetch_add(1, Ordering::SeqCst);
        Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: format!("contents of {}", call.subject),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        }
    }
}

pub(super) struct SleepTool {
    pub started: Arc<Gate>,
    pub release: Arc<Gate>,
    pub cancelled: Arc<Mutex<Vec<CallId>>>,
    pub exited: Arc<AtomicBool>,
}

impl Tool for SleepTool {
    fn name(&self) -> &'static str {
        "run"
    }

    fn kind(&self) -> Kind {
        Kind::Shell
    }

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(Wants::one(Act::Run))
    }

    fn cancel(&self, call: &Call) {
        self.cancelled
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(call.id);
        self.release.open();
    }

    fn run(&self, call: &Call, _: &Claims<'_>, progress: &mut dyn FnMut(&str)) -> Outcome {
        progress(&format!("started {}\n", call.subject));
        self.started.open();
        let ok = self.release.wait();
        self.exited.store(true, Ordering::SeqCst);
        Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: if ok { Status::Ok } else { Status::Error },
            text: format!("finished {}", call.subject),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        }
    }
}

pub(super) struct InnerTools {
    pub read: ReadTool,
    pub sleep: SleepTool,
}

impl Tools for InnerTools {
    fn find(&self, name: &str) -> Option<&dyn Tool> {
        match name {
            "read" => Some(&self.read),
            "run" => Some(&self.sleep),
            _ => None,
        }
    }
}

/// `Arc`-backed wrapper exercising the non-blocking `Tools::start_call` path.
pub(super) struct AsyncTools {
    inner: Arc<InnerTools>,
    handles: Mutex<Vec<std::thread::JoinHandle<()>>>,
}

impl AsyncTools {
    pub(super) fn new(inner: Arc<InnerTools>) -> Self {
        Self {
            inner,
            handles: Mutex::default(),
        }
    }
}

impl Drop for AsyncTools {
    fn drop(&mut self) {
        let handles =
            std::mem::take(&mut *self.handles.lock().unwrap_or_else(PoisonError::into_inner));
        for handle in handles {
            let _ = handle.join();
        }
    }
}

impl Tools for AsyncTools {
    fn find(&self, name: &str) -> Option<&dyn Tool> {
        self.inner.find(name)
    }

    fn start_call(&self, call: Call, allowed: Allowed, post: ToolPost) -> bool {
        let tools = Arc::clone(&self.inner);
        let handle = std::thread::spawn(move || {
            let Some(tool) = tools.find(&call.tool) else {
                return;
            };
            let mut row = |chunk: &str| post.row(call.id, chunk.to_owned());
            let (outcome, class) = writfold_harness::tool::perform_classified(
                tool,
                &call,
                (&allowed, tools.places()),
                &mut row,
            );
            post.done(call.id, outcome, class);
        });
        self.handles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(handle);
        true
    }
}

pub(super) fn call_step(tool: &str, kind: Kind, subject: &str, args: &str) -> ModelStep {
    ModelStep::Call {
        tool: tool.into(),
        kind,
        subject: subject.into(),
        args: args.into(),
    }
}

pub(super) fn done(mut steps: Vec<ModelStep>) -> Vec<ModelStep> {
    steps.push(ModelStep::Done);
    steps
}

pub(super) fn views_of(commands: Vec<Command>) -> Vec<View> {
    commands
        .into_iter()
        .filter_map(|cmd| match cmd {
            Command::Show(view) => Some(view),
            _ => None,
        })
        .collect()
}

pub(super) fn make_inner() -> (Arc<InnerTools>, Arc<Gate>, Arc<Gate>, Arc<AtomicBool>) {
    let started = Arc::new(Gate::default());
    let release = Arc::new(Gate::default());
    let exited = Arc::new(AtomicBool::new(false));
    let inner = Arc::new(InnerTools {
        read: ReadTool {
            finished: Arc::default(),
        },
        sleep: SleepTool {
            started: Arc::clone(&started),
            release: Arc::clone(&release),
            cancelled: Arc::default(),
            exited: Arc::clone(&exited),
        },
    });
    (inner, started, release, exited)
}

//! Integration tests for verdict-aware parallel execution (`native::batch::apart`, #1748):
//! 1. Disjoint read-only calls in one batch run concurrently.
//! 2. A command that may write (`writes_box = true`) runs alone in its tree.
//! 3. An edit of file A and a read of file B whose verdict reads file A
//!    serialize in order, and the read is re-judged after the edit completes.
use super::support::{ConcurrentModel, Gate, call_step, done};
use std::collections::VecDeque;
use std::sync::{
    Arc, Mutex, PoisonError,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
};
use writfold_harness::{
    claim::Claims,
    drive::{Driver, Ports},
    engine::Engine,
    event::{Event, Mode},
    id::AgentId,
    mock::MockPolicy,
    port::{Asked, ModelStep, Policy, Tools},
    site::{CellStamp, Site, Verdict},
    tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool},
    wants::{Act, Places, Want, Wants},
};

struct BarrierRead {
    active: Arc<AtomicUsize>,
    max_active: Arc<AtomicUsize>,
    second_started: Arc<Gate>,
    events: Arc<Mutex<Vec<String>>>,
}

impl Tool for BarrierRead {
    fn name(&self) -> &'static str {
        "read"
    }

    fn kind(&self) -> Kind {
        Kind::Read
    }

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(Wants::one(Act::Read))
    }

    fn run(&self, call: &Call, _: &Claims<'_>, _: &mut dyn FnMut(&str)) -> Outcome {
        let now = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_active.fetch_max(now, Ordering::SeqCst);
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(format!("start:read:{}", call.subject));
        if now >= 2 {
            self.second_started.open();
        } else {
            let _ = self.second_started.wait();
        }
        self.active.fetch_sub(1, Ordering::SeqCst);
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(format!("end:read:{}", call.subject));
        Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: format!("read {}", call.subject),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        }
    }
}

struct TraceEdit {
    active: Arc<AtomicUsize>,
    max_active: Arc<AtomicUsize>,
    edited: Arc<AtomicBool>,
    stamp: Arc<AtomicU64>,
    events: Arc<Mutex<Vec<String>>>,
}

impl Tool for TraceEdit {
    fn name(&self) -> &'static str {
        "edit"
    }

    fn kind(&self) -> Kind {
        Kind::Write
    }

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(Wants::one(Act::Write))
    }

    fn run(&self, call: &Call, _: &Claims<'_>, _: &mut dyn FnMut(&str)) -> Outcome {
        let now = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_active.fetch_max(now, Ordering::SeqCst);
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(format!("start:edit:{}", call.subject));
        std::thread::sleep(std::time::Duration::from_millis(20));
        self.edited.store(true, Ordering::SeqCst);
        self.stamp.store(2, Ordering::SeqCst);
        self.active.fetch_sub(1, Ordering::SeqCst);
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(format!("end:edit:{}", call.subject));
        Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: format!("edited {}", call.subject),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        }
    }
}

struct TraceRun {
    active: Arc<AtomicUsize>,
    max_active: Arc<AtomicUsize>,
    events: Arc<Mutex<Vec<String>>>,
}

impl Tool for TraceRun {
    fn name(&self) -> &'static str {
        "run"
    }

    fn kind(&self) -> Kind {
        Kind::Shell
    }

    fn effects(&self, _: AgentId, call: &Call, _: &dyn Places) -> Result<Wants, String> {
        let mut must = vec![Want::tree(Act::Run)];
        if call.args.contains("\"write\":true") {
            must.push(Want::tree(Act::Write));
        }
        Ok(Wants::must(must))
    }

    fn run(&self, call: &Call, _: &Claims<'_>, _: &mut dyn FnMut(&str)) -> Outcome {
        let now = self.active.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_active.fetch_max(now, Ordering::SeqCst);
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(format!("start:run:{}", call.subject));
        std::thread::sleep(std::time::Duration::from_millis(20));
        self.active.fetch_sub(1, Ordering::SeqCst);
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(format!("end:run:{}", call.subject));
        Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status: Status::Ok,
            text: format!("ran {}", call.subject),
            receipt: Receipt {
                record: None,
                source: None,
                coverage: Coverage::Whole,
                lines: None,
            },
        }
    }
}

struct BatchTools {
    read: BarrierRead,
    edit: TraceEdit,
    run: TraceRun,
}

impl Tools for BatchTools {
    fn find(&self, name: &str) -> Option<&dyn Tool> {
        match name {
            "read" => Some(&self.read),
            "edit" => Some(&self.edit),
            "run" => Some(&self.run),
            _ => None,
        }
    }
}

struct VerdictReadsAPolicy {
    edited: Arc<AtomicBool>,
    stamp: Arc<AtomicU64>,
    read_consults: Arc<AtomicUsize>,
}

impl Policy for VerdictReadsAPolicy {
    fn consult(&mut self, asked: Asked<'_>) -> Verdict {
        if asked.site == Site::PreTool
            && let Some(call) = asked.call
            && call.tool == "read"
            && call.subject == "src/b.rs"
        {
            self.read_consults.fetch_add(1, Ordering::SeqCst);
            if self.edited.load(Ordering::SeqCst) {
                return Verdict::deny("edit of src/a.rs unmet rule for src/b.rs", "re-check");
            }
        }
        Verdict::pass()
    }

    fn read_stamps(&mut self, _agent: AgentId, call: &Call) -> Vec<CellStamp> {
        if call.tool == "read" && call.subject == "src/b.rs" {
            return vec![CellStamp {
                target: "src/a.rs".into(),
                at_judgement: 1,
            }];
        }
        Vec::new()
    }

    fn resample(&mut self, stamps: &[CellStamp]) -> Vec<u64> {
        stamps
            .iter()
            .map(|_| self.stamp.load(Ordering::SeqCst))
            .collect()
    }
}

struct BatchFixture {
    tools: BatchTools,
    max_active: Arc<AtomicUsize>,
    edited: Arc<AtomicBool>,
    stamp: Arc<AtomicU64>,
    events: Arc<Mutex<Vec<String>>>,
}

fn make_tools(wait_for_second: bool) -> BatchFixture {
    let active = Arc::new(AtomicUsize::new(0));
    let max_active = Arc::new(AtomicUsize::new(0));
    let second_started = Arc::new(Gate::default());
    if !wait_for_second {
        second_started.open();
    }
    let edited = Arc::new(AtomicBool::new(false));
    let stamp = Arc::new(AtomicU64::new(1));
    let events = Arc::new(Mutex::new(Vec::new()));
    let tools = BatchTools {
        read: BarrierRead {
            active: Arc::clone(&active),
            max_active: Arc::clone(&max_active),
            second_started,
            events: Arc::clone(&events),
        },
        edit: TraceEdit {
            active: Arc::clone(&active),
            max_active: Arc::clone(&max_active),
            edited: Arc::clone(&edited),
            stamp: Arc::clone(&stamp),
            events: Arc::clone(&events),
        },
        run: TraceRun {
            active: Arc::clone(&active),
            max_active: Arc::clone(&max_active),
            events: Arc::clone(&events),
        },
    };
    BatchFixture {
        tools,
        max_active,
        edited,
        stamp,
        events,
    }
}

#[test]
fn disjoint_reads_in_one_batch_run_concurrently() {
    let fx = make_tools(true);
    let mut model = ConcurrentModel::default();
    model.scripts.insert(
        AgentId::MAIN,
        VecDeque::from([
            done(vec![
                call_step("read", Kind::Read, "src/a.rs", ""),
                call_step("read", Kind::Read, "src/b.rs", ""),
            ]),
            done(vec![ModelStep::Text("done".into())]),
        ]),
    );
    let (mut engine, _) = Engine::new();
    let mut policy = MockPolicy::default();
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &fx.tools,
        journal: None,
    };
    let mut driver = Driver::default();
    driver.push(Event::Mode(Mode::Auto));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "read two files".into(),
        blocks: Vec::new(),
    });
    let _ = driver.settle(&mut engine, &mut ports, 128);
    assert!(driver.idle());
    assert_eq!(
        fx.max_active.load(Ordering::SeqCst),
        2,
        "two disjoint reads in one batch must run concurrently"
    );
}

#[test]
fn writing_command_runs_alone_in_its_tree() {
    let fx = make_tools(false);
    let mut model = ConcurrentModel::default();
    model.scripts.insert(
        AgentId::MAIN,
        VecDeque::from([
            done(vec![
                call_step("run", Kind::Shell, "cargo fmt", r#"{"write":true}"#),
                call_step("read", Kind::Read, "src/b.rs", ""),
            ]),
            done(vec![ModelStep::Text("done".into())]),
        ]),
    );
    let (mut engine, _) = Engine::new();
    let mut policy = MockPolicy::default();
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &fx.tools,
        journal: None,
    };
    let mut driver = Driver::default();
    driver.push(Event::Mode(Mode::Auto));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "write then read".into(),
        blocks: Vec::new(),
    });
    let _ = driver.settle(&mut engine, &mut ports, 128);
    assert!(driver.idle());
    assert_eq!(
        fx.max_active.load(Ordering::SeqCst),
        1,
        "writing command must run alone in its tree"
    );
    let log = fx.events.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(
        log.as_slice(),
        [
            "start:run:cargo fmt",
            "end:run:cargo fmt",
            "start:read:src/b.rs",
            "end:read:src/b.rs"
        ]
    );
}

#[test]
fn edit_and_read_whose_verdict_reads_edited_file_serialize_and_rejudge() {
    let fx = make_tools(false);
    let read_consults = Arc::new(AtomicUsize::new(0));
    let mut policy = VerdictReadsAPolicy {
        edited: fx.edited,
        stamp: fx.stamp,
        read_consults: Arc::clone(&read_consults),
    };
    let mut model = ConcurrentModel::default();
    model.scripts.insert(
        AgentId::MAIN,
        VecDeque::from([
            done(vec![
                call_step(
                    "edit",
                    Kind::Write,
                    "src/a.rs",
                    r#"{"before":"old","after":"new"}"#,
                ),
                call_step("read", Kind::Read, "src/b.rs", ""),
            ]),
            done(vec![ModelStep::Text("done".into())]),
        ]),
    );
    let (mut engine, _) = Engine::new();
    let mut ports = Ports {
        model: &mut model,
        policy: &mut policy,
        tools: &fx.tools,
        journal: None,
    };
    let mut driver = Driver::default();
    driver.push(Event::Mode(Mode::Auto));
    driver.push(Event::Prompt {
        agent: AgentId::MAIN,
        text: "edit A and read B".into(),
        blocks: Vec::new(),
    });
    let _ = driver.settle(&mut engine, &mut ports, 128);
    assert!(driver.idle());
    assert_eq!(
        fx.max_active.load(Ordering::SeqCst),
        1,
        "edit A and read B (whose verdict read A) must NOT run concurrently"
    );
    assert!(
        read_consults.load(Ordering::SeqCst) >= 2,
        "read B must be re-judged after edit A completes"
    );
    let log = fx.events.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(
        log.as_slice(),
        ["start:edit:src/a.rs", "end:edit:src/a.rs"],
        "read B must not start after edit A unmet its rule: {log:?}"
    );
}

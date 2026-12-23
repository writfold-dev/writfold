//! What an agent is told of its tasks' ends, and the wake (#989). Whether
//! an end is due, and whether it may start a turn, are `native::task`'s.
use super::Held;
use crate::engine::Engine;
use crate::event::{Command, Released, View};
use crate::id::AgentId;
use crate::site::Injection;
use crate::turn::{Ended, Input, Phase};
use writfold_core::native::budget;
use writfold_core::native::task::{self, How, Last, Quiet, Sitting, Stopper};

/// `3 m 12 s`.
fn span(seconds: u64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match (hours, minutes) {
        (0, 0) => format!("{seconds} s"),
        (0, _) => format!("{minutes} m {seconds} s"),
        _ => format!("{hours} h {minutes} m"),
    }
}

/// The note's row for one ended task.
fn row(held: &Held) -> Option<String> {
    let task::State::Ended(how) = held.task.state else {
        return None;
    };
    let id = held.task.id;
    let took = held.took.map_or_else(String::new, |(ran_s, lines)| {
        let s = if lines == 1 { "" } else { "s" };
        format!(" after {} · {lines} line{s}", span(ran_s))
    });
    let how = match how {
        How::Exit { code, whole } => {
            let cut = if whole { "" } else { ", output may be missing" };
            format!("ended: exit {code}{took}{cut}")
        }
        How::Stopped(Stopper::Operator) => "ended: stopped by the operator".to_owned(),
        How::Stopped(Stopper::Agent(agent)) => format!("ended: stopped by agent {agent}"),
        How::OwnerEnded => "ended: its agent ended".to_owned(),
        How::SessionEnded => "ended with the session".to_owned(),
        How::Limit => format!("ended: stopped at the {} hour limit", held.life_s / 3600),
        How::Lost => {
            return Some(format!(
                "task {id} ({}) was running when the session ended. It is not running now.",
                held.command
            ));
        }
        How::NotStarted => {
            let why = held.unstarted.as_deref().unwrap_or("no reason was kept");
            return Some(format!("task {id} not started: {why}"));
        }
    };
    let read = if held.gone {
        String::new()
    } else {
        format!(" · read: task {{\"id\": {id}, \"do\": \"read\"}}")
    };
    Some(format!("task {id} {how}{read}"))
}

impl Engine {
    /// The numbers of the tasks of `agent` that run.
    pub fn running_tasks(&self, agent: AgentId) -> Vec<u64> {
        self.running_of(agent).map(|held| held.task.id).collect()
    }

    fn running_of(&self, agent: AgentId) -> impl Iterator<Item = &Held> {
        let owner = u64::from(agent.0);
        (self.tasks.held.iter())
            .filter(move |held| held.task.owner == owner && task::takes(held.task))
    }

    /// What a context cut puts back of the tasks of `agent` that run: each
    /// with its command; nothing when none does.
    pub(crate) fn running_row(&self, agent: AgentId) -> Option<Injection> {
        let rows: Vec<String> = (self.running_of(agent))
            .map(|held| {
                let id = held.task.id;
                format!(
                    "task {id} is running: {} · read: task {{\"id\": {id}, \"do\": \"read\"}}",
                    held.command
                )
            })
            .collect();
        (!rows.is_empty()).then(|| Injection {
            source: "tasks".to_owned(),
            text: rows.join("\n"),
            required: true,
        })
    }

    /// The rows of the ends `agent` has not been told, which now it is.
    pub(crate) fn told_tasks(&mut self, agent: AgentId) -> Vec<String> {
        let reader = u64::from(agent.0);
        let mut rows = Vec::new();
        for held in &mut self.tasks.held {
            if task::due(held.task, reader) {
                rows.extend(row(held));
                held.task = task::noted(held.task, reader);
            }
        }
        rows
    }

    /// Put the ends `agent` has not heard of into the request that leaves,
    /// after every result in it: one note however many.
    pub(crate) fn note_tasks(
        &mut self,
        agent: AgentId,
        released: &mut Vec<Released>,
        out: &mut Vec<Command>,
    ) {
        let rows = self.told_tasks(agent);
        if rows.is_empty() {
            return;
        }
        let (source, text) = ("tasks".to_owned(), rows.join("\n"));
        out.push(Command::Show(View::Injected {
            agent,
            source: source.clone(),
            text: text.clone(),
        }));
        released.push(Released::Note { source, text });
    }

    /// The main agent's turn ended so.
    pub(crate) fn turn_over(&mut self, how: Ended) {
        self.tasks.last = Some(match how {
            Ended::Interrupted => Last::Stopped,
            Ended::Settled | Ended::Unsettled | Ended::Declined | Ended::Held => Last::ByItself,
        });
    }

    /// The main agent's turn ended because its request failed.
    pub(crate) fn turn_failed(&mut self) {
        self.tasks.last = Some(Last::Failed);
    }

    /// The operator spoke: the wakes are counted again.
    pub(crate) fn operator_spoke(&mut self) {
        self.tasks.wakes = task::counted(self.tasks.wakes, true);
        self.tasks.waking = false;
        self.tasks.barred = false;
    }

    /// Whether an ended task may start a turn now. The host adds what only
    /// it knows: that nothing of the operator's waits in its prompt box.
    pub fn wake_due(&self) -> bool {
        let Some(last) = self.tasks.last.filter(|_| !self.tasks.barred) else {
            return false;
        };
        let settings = self.standings.tasks;
        let quiet = Quiet {
            sitting: if self.no_operator {
                Sitting::Headless
            } else {
                Sitting::Terminal
            },
            idle: self.phase(AgentId::MAIN) == Some(Phase::Idle)
                && self.free()
                && !self.tasks.over
                && self.waiting().is_empty(),
            last,
            wakes: self.tasks.wakes,
            limit: settings.wakes,
            on: settings.wake,
        };
        (self.tasks.held.iter()).any(|held| task::wakes(held.task, quiet))
    }

    /// How often the model was woken since the operator's last prompt, when
    /// an end now waits that would wake it but for that: it has woken as
    /// often as it may.
    pub fn wakes_spent(&self) -> Option<u32> {
        let settings = self.standings.tasks;
        // As a quiet terminal with no wake yet would judge it.
        let fresh = Quiet {
            sitting: Sitting::Terminal,
            idle: true,
            last: Last::ByItself,
            wakes: 0,
            limit: 1,
            on: settings.wake,
        };
        let spent = !self.no_operator && self.tasks.wakes >= settings.wakes;
        let waits = (self.tasks.held.iter()).any(|held| task::wakes(held.task, fresh));
        (spent && waits && self.tasks.wakes > 0).then_some(self.tasks.wakes)
    }

    /// The last row of a main turn that settled with tasks of its running.
    pub(crate) fn still_running(&self, how: Ended, out: &mut Vec<Command>) {
        let count = self.running_of(AgentId::MAIN).count();
        if how != Ended::Settled || count == 0 {
            return;
        }
        let s = if count == 1 { "" } else { "s" };
        out.push(Command::Show(View::Notice {
            agent: AgentId::MAIN,
            text: format!("settled · {count} task{s} still running"),
        }));
    }

    /// The prompt site answered `agent`'s opening turn. `true` when it
    /// refused a woken one, which is then said nothing of: the note stays
    /// for the operator's next prompt, and nothing wakes before it.
    pub(crate) fn wake_refused(
        &mut self,
        agent: AgentId,
        passed: bool,
        out: &mut Vec<Command>,
    ) -> bool {
        if agent != AgentId::MAIN || !std::mem::take(&mut self.tasks.waking) {
            return false;
        }
        if passed {
            // No prompt row says it: without this the terminal thinks the
            // turn is idle, and Esc and leaving would not stop it.
            out.push(Command::Show(View::AgentStatus {
                agent,
                status: "thinking".to_owned(),
            }));
            out.push(Command::Show(View::Notice {
                agent,
                text: "woken: a background task ended".to_owned(),
            }));
        }
        self.tasks.barred = !passed;
        !passed
    }

    /// Start a turn whose prompt is the note: nothing of the operator's is
    /// added to the conversation, and the request carries the note.
    pub(super) fn task_wake(&mut self, out: &mut Vec<Command>) {
        if !self.wake_due() {
            return;
        }
        self.tasks.wakes = task::counted(self.tasks.wakes, false);
        self.tasks.waking = true;
        let fuel = self.limits.root_fuel;
        if let Some(state) = self.agents.get_mut(&AgentId::MAIN) {
            state.prompt = None;
            state.budget = budget::root(fuel, budget::DEFAULT_DEPTH);
        }
        let wait = self.fresh();
        self.advance(AgentId::MAIN, Input::Prompt(wait), out);
    }
}

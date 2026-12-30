//! Canonical 5-word session presence from `Engine` (#950, #1604).
//!
//! One function of the engine's state (`Engine::session_presence`) returns at
//! most one word (`working`, `asking`, `waiting`, `held`, `idle`) and its
//! operator-facing reason phrase. Under an open goal it delegates directly to
//! Core's proved [`writfold_core::native::goal::said`] and
//! [`writfold_core::native::goal::reason`]; for background tasks it asks
//! `Engine::waiting_can_wake` directly rather than duplicating any wake rule.
use crate::{
    engine::Engine,
    event::{Command, SessionPresence, SessionWord, TaskView, View},
    id::AgentId,
    turn::Phase,
};
use writfold_core::native::{
    goal::{self, Reason as GoalReason, State as GoalState, Word as GoalWord},
    task::{self, Last, MAIN},
};

/// Operator-facing wording for [`GoalReason`] (`docs/design/goal.md`, #1604).
pub fn goal_reason_words(reason: GoalReason, stops: u64) -> String {
    match reason {
        GoalReason::Allowance => "out of requests".to_owned(),
        GoalReason::EndedEarly => format!("ended early, {stops} times"),
        GoalReason::Stopped => "stopped by you".to_owned(),
        GoalReason::Failed => "a request failed".to_owned(),
        GoalReason::Declined => "prompt refused".to_owned(),
        GoalReason::Withheld => "a result was not recorded".to_owned(),
        GoalReason::Resumed => "opened again".to_owned(),
        GoalReason::Unwoken => "nothing wakes it".to_owned(),
    }
}

impl Engine {
    /// Emit `View::Task(TaskView::Presence(..))` whenever the canonical word
    /// or phrase changed. Plain sessions with `word: None` stay quiet.
    pub(in crate::engine) fn emit_presence(&mut self, out: &mut Vec<Command>) {
        let next = self.session_presence();
        if next != self.tasks.last_presence {
            self.tasks.last_presence = next.clone();
            out.push(Command::Show(View::Task(TaskView::Presence(next))));
        }
    }

    /// Whether an already-ended marked task is waiting only for typing grace
    /// to end before waking the main agent.
    pub(super) fn has_wakeable_untold_task(&self) -> bool {
        let quiet = self.tasks.quiet(true);
        self.tasks
            .entries
            .iter()
            .any(|e| self.goal_wake(task::wakes(e.task, quiet)))
    }

    /// Number of active things running beside the main agent (live children +
    /// running background tasks).
    fn running_beside_main(&self) -> usize {
        let children = self
            .agents
            .values()
            .filter(|a| {
                a.parent.is_some() && a.life.state == crate::engine::lifecycle::AgentState::Working
            })
            .count();
        let tasks = self
            .tasks
            .entries
            .iter()
            .filter(|e| task::takes(e.task))
            .count();
        children.saturating_add(tasks)
    }

    fn running_phrase(&self) -> String {
        match self.running_beside_main() {
            0 => String::new(),
            n => format!("{n} running"),
        }
    }

    fn waiting_phrase(&self, under_goal: bool) -> String {
        if self.tasks.typing && (self.waiting_can_wake() || self.has_wakeable_untold_task()) {
            return "goes on when you pause or send".to_owned();
        }
        let handed = crate::engine::lifecycle::handed_over_addresses(self);
        if !handed.is_empty() {
            return match handed.as_slice() {
                [one] => format!("for child {one}"),
                many => format!("for {} children", many.len()),
            };
        }
        if !under_goal && self.tasks.wakes > 0 && self.tasks.config.wakes > 0 {
            let left = self.tasks.config.wakes.saturating_sub(self.tasks.wakes);
            return format!("{left} of {} wakes left", self.tasks.config.wakes);
        }
        let marked: Vec<u64> = self
            .tasks
            .entries
            .iter()
            .filter(|e| e.task.owner == MAIN && e.task.marked && task::takes(e.task))
            .map(|e| e.task.id)
            .collect();
        match marked.as_slice() {
            [id] => format!("for task {id}"),
            many if !many.is_empty() => format!("for {} tasks", many.len()),
            _ => String::new(),
        }
    }

    fn task_held_phrase(&self) -> String {
        if !self.tasks.config.wake || self.tasks.config.wakes == 0 {
            return "waking is off".to_owned();
        }
        if self.tasks.last == Last::Stopped {
            return "you stopped the last turn".to_owned();
        }
        if self.tasks.wakes >= self.tasks.config.wakes {
            return format!("{} wakes used · send a prompt to go on", self.tasks.wakes);
        }
        if matches!(self.goal.0, GoalState::Ended(_)) {
            return "goal ended · send a prompt to go on".to_owned();
        }
        "send a prompt to go on".to_owned()
    }

    /// One canonical function of the engine's state giving at most one word
    /// (`asking`, `working`, `waiting`, `held`, `idle`) and its operator
    /// phrase (#950, #1604). Returns `word: None` on a plain turn with no open
    /// goal, nothing in the background, and requests remaining.
    pub fn session_presence(&self) -> SessionPresence {
        let main_busy = self.phase(AgentId::MAIN).is_some_and(|p| p != Phase::Idle);
        let child_busy = self.agents.values().any(|a| {
            a.parent.is_some()
                && a.life.state == crate::engine::lifecycle::AgentState::Working
                && a.life.owner != Some(crate::engine::lifecycle::TurnOwner::Session)
        });
        let handed_over = crate::engine::lifecycle::has_handed_over_turn(self);
        let running = main_busy || child_busy;
        let asking = !self.waiting.is_empty();
        if let GoalState::Open(g) = self.goal.0 {
            let live_left = self.goal_left().unwrap_or(g.left);
            let live_goal = goal::Goal {
                left: live_left,
                ..g
            };
            let task_wakes =
                self.waiting_can_wake() || (self.tasks.typing && self.has_wakeable_untold_task());
            let wakes = goal::has_open_work(task_wakes, handed_over, false);
            let word = goal::said(&live_goal, running, asking, wakes, self.tasks.last_goal_end);
            return match word {
                GoalWord::Asking => SessionPresence {
                    word: Some(SessionWord::Asking),
                    phrase: self.running_phrase(),
                },
                GoalWord::Working => SessionPresence {
                    word: Some(SessionWord::Working),
                    phrase: self.running_phrase(),
                },
                GoalWord::Waiting => SessionPresence {
                    word: Some(SessionWord::Waiting),
                    phrase: self.waiting_phrase(true),
                },
                GoalWord::Held(_) => {
                    let why = goal::reason(&live_goal, self.tasks.last_goal_end);
                    SessionPresence {
                        word: Some(SessionWord::Held),
                        phrase: goal_reason_words(why, live_goal.stops),
                    }
                }
                GoalWord::Idle => SessionPresence {
                    word: Some(SessionWord::Idle),
                    phrase: self.running_phrase(),
                },
            };
        }
        self.plain_presence(running, asking)
    }

    fn plain_presence(&self, running: bool, asking: bool) -> SessionPresence {
        let running_tasks = self
            .tasks
            .entries
            .iter()
            .filter(|e| task::takes(e.task))
            .count();
        let untold = self.has_untold_task_end();
        let beside = self.running_beside_main();
        if !asking && !running && self.ran_out {
            return SessionPresence {
                word: Some(SessionWord::Held),
                phrase: "out of requests · send a prompt to go on".to_owned(),
            };
        }
        if beside == 0 && !untold {
            return SessionPresence::default();
        }
        if asking {
            return SessionPresence {
                word: Some(SessionWord::Asking),
                phrase: self.running_phrase(),
            };
        }
        if running {
            return SessionPresence {
                word: Some(SessionWord::Working),
                phrase: self.running_phrase(),
            };
        }
        if self.tasks.typing && (self.waiting_can_wake() || self.has_wakeable_untold_task()) {
            return SessionPresence {
                word: Some(SessionWord::Waiting),
                phrase: "goes on when you pause or send".to_owned(),
            };
        }
        if untold {
            return SessionPresence {
                word: Some(SessionWord::Held),
                phrase: self.task_held_phrase(),
            };
        }
        if self.has_running_marked_task() || crate::engine::lifecycle::has_handed_over_turn(self) {
            if self.waiting_can_wake() || crate::engine::lifecycle::has_handed_over_turn(self) {
                return SessionPresence {
                    word: Some(SessionWord::Waiting),
                    phrase: self.waiting_phrase(false),
                };
            }
            return SessionPresence {
                word: Some(SessionWord::Held),
                phrase: self.task_held_phrase(),
            };
        }
        SessionPresence {
            word: Some(SessionWord::Idle),
            phrase: format!("{running_tasks} running"),
        }
    }
}

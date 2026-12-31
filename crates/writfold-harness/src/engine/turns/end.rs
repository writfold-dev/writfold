//! Turn ending and child reporting (`ended`, `end_owned`, `sealed`, `report_end`).
use crate::{
    engine::{
        Engine,
        lifecycle::{AgentState, wake::try_wake_handed_over},
        report::Counting,
    },
    event::{Command, View},
    id::AgentId,
    turn::Ended,
};

impl Engine {
    pub(in crate::engine) fn ended(&mut self, agent: AgentId, how: Ended, out: &mut Vec<Command>) {
        let how = self.settle_owed_end(agent, how, out);
        self.note_ran_out(agent, how, out);
        out.push(Command::Show(View::TurnEnded { agent, how }));
        self.drop_brought(agent);
        self.keep_owed(agent, how);
        self.end_owned(agent, out);
        // Only a closing end (Interrupted / Declined / Held) seals a child's
        // own tree immediately; a normal end (Settled / Unsettled) lets the
        // child rest with its tree open until `adopt`, `stop`, or session end (#1839).
        let closing = matches!(how, Ended::Interrupted | Ended::Declined | Ended::Held);
        let own = closing.then(|| {
            self.agents.get_mut(&agent).filter(|state| {
                matches!(state.tree, crate::engine::Tree::Own(_)) && state.life.sealed.is_none()
            })
        });
        if let Some(Some(state)) = own {
            state.life.sealing = Some(how);
            out.push(Command::Seal { agent });
            return;
        }
        self.report_end(agent, how, out);
    }

    fn end_owned(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        self.drop_hold(agent, out);
        self.interrupt_children(agent, out);
        self.tasks_on_owner_ended(agent, out);
    }

    /// The edge sealed a child's tree: its report or pending `adopt` can proceed.
    pub(in crate::engine) fn sealed(
        &mut self,
        agent: AgentId,
        note: String,
        out: &mut Vec<Command>,
    ) {
        let (sealing, pending_adopt) = match self.agents.get_mut(&agent) {
            Some(state) => {
                state.life.sealed = Some(note);
                (state.life.sealing.take(), state.life.pending_adopt.take())
            }
            None => return,
        };
        if let Some(how) = sealing {
            self.report_end(agent, how, out);
        }
        if let Some((_, call)) = pending_adopt {
            self.dispatch_adopt(agent, &call, out);
        }
    }

    fn report_end(&mut self, agent: AgentId, how: Ended, out: &mut Vec<Command>) {
        let broke = self.broke.remove(&agent);
        let child_task_notes = self.take_child_task_notes(agent);
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        state.calls.clear();
        state.last_text.clear();
        state.life.waiting_call = None;
        let mut tail = std::mem::take(&mut state.tail);
        let before = std::mem::take(&mut state.said_before);
        if tail.is_empty() && how == Ended::Interrupted {
            tail = before;
        }
        let stopped = std::mem::take(&mut state.stopped);
        let spent = how == Ended::Interrupted && std::mem::take(&mut state.spent);
        let mut notes: Vec<String> = (stopped.iter())
            .map(|(call, unsure)| crate::engine::report::stopped_note(call, *unsure))
            .collect();
        notes.extend(child_task_notes);
        notes.extend(state.life.sealed.clone().filter(|note| !note.is_empty()));
        if how == Ended::Unsettled
            && let Some(owed) = state.owed.take()
        {
            notes.push(format!("it ended with its stop still owing: {owed}"));
        }
        notes.extend(self.passed_owed_notes(agent));
        let place = self.placed(agent);
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        if state.parent.is_some()
            && let Some(why) = broke.as_deref()
        {
            let lower = why.to_ascii_lowercase();
            if lower.contains("429")
                || lower.contains("limit")
                || lower.contains("quota")
                || lower.contains("spent")
            {
                notes.push(format!("read agent:{}", state.address));
            }
        }
        let name = state
            .address
            .rsplit('/')
            .next()
            .unwrap_or("main")
            .to_owned();
        let budget = state.budget;
        let counting = Counting {
            name,
            how,
            spent,
            notes,
            message: tail,
            broke,
            place,
            requests: (
                budget
                    .granted
                    .saturating_sub(budget.fuel.saturating_add(budget.reserved)),
                budget.granted,
            ),
            tokens: state.used.used.total.unwrap_or(0),
        };
        let parent = state.parent;
        finalize_end(self, agent, parent, how, spent, counting, out);
    }
}

fn finalize_end(
    engine: &mut Engine,
    agent: AgentId,
    parent: Option<(AgentId, crate::id::CallId)>,
    how: Ended,
    spent: bool,
    counting: Counting,
    out: &mut Vec<Command>,
) {
    let closing = matches!(how, Ended::Interrupted | Ended::Declined | Ended::Held);
    // Return everything lent for this turn BEFORE the child rests or closes (#1839).
    if let Some((parent_id, _)) = parent {
        engine.propagate_passed_owed(agent, parent_id, out);
        engine.give_back(agent, parent_id);
    }
    if parent.is_some() {
        if closing {
            if let Some(s) = engine.agents.get_mut(&agent) {
                s.life.state = AgentState::Closed;
                s.finished = true;
            }
            engine.close_box(agent, out);
        } else {
            if let Some(s) = engine.agents.get_mut(&agent) {
                s.life.state = AgentState::Resting;
                s.finished = false;
            }
            // Bounce mail still waiting for the ended turn, then keep the
            // box open for any future continued turn (#1839).
            engine.close_box(agent, out);
            engine.mail.open(agent);
        }
    } else {
        super::super::mail::bounce_program_on_end(engine, agent, how, out);
    }
    if how == Ended::Interrupted && agent == AgentId::MAIN {
        engine.give_waiting_back(out);
    }
    if agent == AgentId::MAIN {
        engine.tasks_on_main_ended(how, spent, counting.broke.is_some());
        engine.try_wake_tasks(out);
        try_wake_handed_over(engine, out);
    }
    if parent.is_some() {
        engine.counting.insert(agent, counting);
        out.push(Command::Count { agent });
    }
}

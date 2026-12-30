//! Turn ending and child reporting (`ended`, `end_owned`, `sealed`, `report_end`).
use crate::{
    engine::{Engine, report::Counting},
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
        let own = self.agents.get_mut(&agent).filter(|state| {
            matches!(state.tree, crate::engine::Tree::Own(_)) && state.sealed.is_none()
        });
        if let Some(state) = own {
            state.sealing = Some(how);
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

    /// The edge sealed a child's tree: its report can be made.
    pub(in crate::engine) fn sealed(
        &mut self,
        agent: AgentId,
        note: String,
        out: &mut Vec<Command>,
    ) {
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        let Some(how) = state.sealing.take() else {
            return;
        };
        state.sealed = Some(note);
        self.report_end(agent, how, out);
    }

    fn report_end(&mut self, agent: AgentId, how: Ended, out: &mut Vec<Command>) {
        let broke = self.broke.remove(&agent);
        let child_task_notes = self.take_child_task_notes(agent);
        let Some(state) = self.agents.get_mut(&agent) else {
            return;
        };
        state.calls.clear();
        state.last_text.clear();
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
        notes.extend(state.sealed.clone().filter(|note| !note.is_empty()));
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
        state.finished = parent.is_some();
        if parent.is_some() {
            self.close_box(agent, out);
        } else {
            super::super::mail::bounce_program_on_end(self, agent, how, out);
        }
        if how == Ended::Interrupted && agent == AgentId::MAIN {
            self.give_waiting_back(out);
        }
        if agent == AgentId::MAIN {
            self.tasks_on_main_ended(how, spent, counting.broke.is_some());
            self.try_wake_tasks(out);
        }
        if let Some((parent_id, _)) = parent {
            self.propagate_passed_owed(agent, parent_id, out);
            self.give_back(agent, parent_id);
        }
        if parent.is_some() {
            self.counting.insert(agent, counting);
            out.push(Command::Count { agent });
        }
    }
}

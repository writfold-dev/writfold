//! The test host (#527): journals each release and answers each `Count`
//! from the journal alone, so every step of every engine test also checks
//! that the journal's fold equals what the engine counted itself.
use super::{Engine, report};
use crate::event::{Command, Event};

impl Engine {
    /// Apply one event and, as the host does, journal each release and
    /// answer each `Count` from the journal alone. Every step of every test
    /// then checks that the journal's fold equals what the engine counted
    /// itself (#527).
    #[cfg(test)]
    pub fn step(&mut self, event: Event) -> Vec<Command> {
        let mut out = self.step_raw(event);
        let mut at = 0;
        while at < out.len() {
            match &out[at] {
                Command::Release(release) => self.tape.push(*release),
                Command::Count { agent } => {
                    let agent = *agent;
                    let tally = report::fold(&self.tape, agent);
                    let own = self.agents.get(&agent).map(|state| state.tally);
                    assert_eq!(Some(tally), own, "the journal's count is not the engine's");
                    let more = self.step_raw(Event::Counted { agent, tally });
                    out.extend(more);
                }
                _ => {}
            }
            at += 1;
        }
        out
    }
}

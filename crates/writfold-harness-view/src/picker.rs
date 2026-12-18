//! The agent picker: moving through the agent rows, opening one agent's
//! transcript, stopping a child (#530).
//!
//! A pure reducer: `(Picker, Key, roster) -> (Picker, Option<Action>)`.
//! Moving, opening and closing return no action, by type, and the engine
//! has no event for them, so the picker changes what the operator sees and
//! nothing any agent sees. The focus is an [`AgentId`], never a row index:
//! rows that appear, fold or finish between a key and its handling never
//! move the target of a stop.
use crate::scene::Scene;
use writfold_harness::id::AgentId;

/// Where the operator's keys go.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    /// The prompt has the keys.
    Off,
    /// The agent rows have the keys.
    List,
    /// One agent's transcript is open over the session.
    Open,
}

/// A key the picker takes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Up,
    Down,
    Enter,
    Esc,
    /// `x` in the list, `Ctrl+X` in an opened view.
    Stop,
    /// The next agent, in an opened view.
    Tab,
}

/// What the picker asks of the engine. The only way it reaches an agent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Stop(AgentId),
}

/// The mode after `key`, whatever the roster: the input thread uses this
/// to know where the next key goes without asking the loop.
pub fn after(mode: Mode, key: Key) -> Mode {
    match (mode, key) {
        (Mode::Off, Key::Down) => Mode::List,
        (Mode::List, Key::Enter) => Mode::Open,
        (Mode::List | Mode::Open, Key::Esc) => Mode::Off,
        (current, _) => current,
    }
}

/// The agents the rows show, in tree order (each child under its parent,
/// in spawn order), with their depth. Empty while no child is at work or
/// waiting for its parent's turn to end: the status line says enough.
pub fn roster(scene: &Scene) -> Vec<(AgentId, usize)> {
    let shown =
        |agent: AgentId| (scene.agents.iter()).any(|row| row.agent == agent && !row.retired);
    let children = scene
        .agents
        .iter()
        .any(|row| row.parent.is_some() && !row.retired);
    let mut out = Vec::new();
    if !children {
        return out;
    }
    let mut stack: Vec<(AgentId, usize)> = (scene.agents.iter().rev())
        .filter(|row| row.parent.is_none())
        .map(|row| (row.agent, 0))
        .collect();
    while let Some((agent, depth)) = stack.pop() {
        if !shown(agent) || out.iter().any(|(seen, _)| *seen == agent) {
            continue;
        }
        out.push((agent, depth));
        let kids = (scene.agents.iter().rev()).filter(|row| row.parent == Some(agent));
        stack.extend(kids.map(|row| (row.agent, depth.saturating_add(1))));
    }
    out
}

/// The picker's state: its mode and the focused agent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Picker {
    pub mode: Mode,
    pub focus: Option<AgentId>,
}

impl Default for Picker {
    /// Off, with nothing focused.
    fn default() -> Self {
        Picker {
            mode: Mode::Off,
            focus: None,
        }
    }
}

impl Picker {
    /// Take one key against the agents now shown.
    pub fn key(&mut self, key: Key, roster: &[AgentId]) -> Option<Action> {
        if roster.is_empty() {
            *self = Picker::default();
            return None;
        }
        let at = self
            .focus
            .and_then(|focus| roster.iter().position(|agent| *agent == focus));
        let step = |by: isize| {
            let from = at.unwrap_or(0);
            let to = from
                .saturating_add_signed(by)
                .min(roster.len().saturating_sub(1));
            roster.get(to).copied()
        };
        let mut action = None;
        match (self.mode, key) {
            (Mode::Off, Key::Down) => {
                // Start on the first child: the root is the prompt's agent.
                self.focus = roster.get(1).or(roster.first()).copied();
            }
            (Mode::List, Key::Up) => self.focus = step(-1),
            (Mode::List, Key::Down) => self.focus = step(1),
            (Mode::Open, Key::Tab) => {
                let next = at.map_or(0, |at| at.saturating_add(1) % roster.len());
                self.focus = roster.get(next).copied();
            }
            (Mode::List | Mode::Open, Key::Stop) => action = self.focus.map(Action::Stop),
            _ => {}
        }
        self.mode = after(self.mode, key);
        self.focus = match self.mode {
            Mode::Off => None,
            // A focused agent that is no longer shown gives way to the root.
            _ => (self.focus.filter(|focus| roster.contains(focus))).or(roster.first().copied()),
        };
        action
    }

    /// The roster changed: with nothing left to show, the picker closes.
    /// True when it closed.
    pub fn settle(&mut self, roster: &[AgentId]) -> bool {
        if self.mode != Mode::Off && roster.is_empty() {
            *self = Picker::default();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;

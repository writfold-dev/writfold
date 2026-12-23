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

/// A row under the status box: an agent, or a background task (#989).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Item {
    Agent(AgentId),
    Task(u64),
}

impl Item {
    const ROOT: Item = Item::Agent(AgentId::MAIN);

    /// The agent the row is of, when it is an agent's.
    pub fn agent(self) -> Option<AgentId> {
        match self {
            Item::Agent(agent) => Some(agent),
            Item::Task(_) => None,
        }
    }

    fn child(self) -> bool {
        self != Item::ROOT && self.agent().is_some()
    }
}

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
    /// `x`, in the list and in an opened view: ask to stop the focused
    /// agent. Only `y` after it stops anything.
    Stop,
    /// `y` while a stop waits for its answer.
    Yes,
    /// Any other key while a stop waits: the agent is kept.
    Other,
    /// A press on a row: focus it, open it if it is the focused agent's,
    /// or, on the root, go back to it.
    Click(Item),
    /// The next agent, in an opened view.
    Tab,
    /// Ctrl+T: open a child's live transcript from anywhere, or move to
    /// the next child when one is open. Esc comes back.
    Jump,
    /// `m`, in the list and in an opened view: one line of mail for the
    /// focused child. Typing the line is the edge's; the picker holds who
    /// it is for.
    Mail,
    /// Enter, while a line of mail is being written: send it.
    Send,
    /// Esc, while a line of mail is being written: drop it.
    Cancel,
}

/// What the picker asks of the engine. The only way it reaches an agent.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Stop(AgentId),
    /// Stop this background task, as the operator.
    StopTask(u64),
    /// Send the line just written to this agent, as the operator's.
    Mail(AgentId),
}

/// The mode after `key`, whatever the roster: the input thread uses this
/// to know where the next key goes without asking the loop.
pub fn after(mode: Mode, key: Key) -> Mode {
    match (mode, key) {
        (Mode::Off, Key::Down) => Mode::List,
        (Mode::List, Key::Enter) | (Mode::Off | Mode::List, Key::Jump) => Mode::Open,
        (Mode::List | Mode::Open, Key::Esc) => Mode::Off,
        (current, _) => current,
    }
}

/// The rows that can be moved through: the agents, then the background
/// tasks, each agent with its depth.
pub fn roster(scene: &Scene) -> Vec<(Item, usize)> {
    let agents = agents(scene)
        .into_iter()
        .map(|(agent, depth)| (Item::Agent(agent), depth));
    let tasks = scene.tasks.iter().map(|task| (Item::Task(task.id), 0));
    agents.chain(tasks).collect()
}

/// The agents the rows show, in tree order (each child under its parent,
/// in spawn order), with their depth. Empty while no child is at work or
/// waiting for its parent's turn to end: the status line says enough.
pub fn agents(scene: &Scene) -> Vec<(AgentId, usize)> {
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
    pub focus: Option<Item>,
    /// The row a stop waits on, fixed by identity when `x` was pressed.
    pub confirm: Option<Item>,
    /// The agent a line of mail is for, fixed by identity at `m`.
    pub mailing: Option<AgentId>,
}

impl Default for Picker {
    /// Off, with nothing focused.
    fn default() -> Self {
        Picker {
            mode: Mode::Off,
            focus: None,
            confirm: None,
            mailing: None,
        }
    }
}

impl Picker {
    /// Take one key against the agents now shown.
    pub fn key(&mut self, key: Key, roster: &[Item]) -> Option<Action> {
        if roster.is_empty() {
            *self = Picker::default();
            return None;
        }
        let at = self
            .focus
            .and_then(|focus| roster.iter().position(|item| *item == focus));
        // The root is the prompt's own agent: a list starts below it.
        let below = || (roster.iter().find(|item| **item != Item::ROOT)).or(roster.first());
        let step = |by: isize| {
            let from = at.unwrap_or(0);
            let to = from
                .saturating_add_signed(by)
                .min(roster.len().saturating_sub(1));
            roster.get(to).copied()
        };
        if let Some(target) = self.mailing {
            // A line of mail: Enter sends it to the agent chosen at `m`
            // (if it is still shown), Esc drops it; nothing else moves.
            return self.mail_key(key, target, roster);
        }
        if let Some(target) = self.confirm.take() {
            // The answer to a stop: `y` stops the agent asked about, if it
            // is still shown; any other key keeps it. Nothing else moves.
            let shown = key == Key::Yes && roster.contains(&target);
            return shown.then_some(match target {
                Item::Agent(agent) => Action::Stop(agent),
                Item::Task(id) => Action::StopTask(id),
            });
        }
        if let Key::Click(item) = key {
            self.click(item, roster);
            return None;
        }
        match (self.mode, key) {
            (Mode::Off, Key::Down) => self.focus = below().copied(),
            // Only an agent has a transcript to open.
            (Mode::Off, Key::Jump) => {
                let child = roster.iter().find(|item| item.child())?;
                self.focus = Some(*child);
            }
            (Mode::Open, Key::Jump) => {
                // The next child; the root is only reached by Esc.
                let after = at.map_or(0, |at| at.saturating_add(1));
                let next = (roster.iter().skip(after).chain(roster)).find(|item| item.child());
                self.focus = next.or(roster.first()).copied();
            }
            // A task's row opens nothing.
            (Mode::List, Key::Enter) if self.focus.is_some_and(|item| item.agent().is_none()) => {
                return None;
            }
            (Mode::List, Key::Up) => self.focus = step(-1),
            (Mode::List, Key::Down) => self.focus = step(1),
            (Mode::Open, Key::Tab) => {
                let after = at.map_or(0, |at| at.saturating_add(1));
                let next = (roster.iter().skip(after).chain(roster)).find(|i| i.agent().is_some());
                self.focus = next.copied();
            }
            (Mode::List | Mode::Open, Key::Stop) => self.confirm = self.focus,
            (Mode::List | Mode::Open, Key::Mail) => {
                // The root is not mailed: it is the prompt's own agent.
                let child = self.focus.filter(|focus| focus.child());
                self.mailing = child.and_then(Item::agent);
            }
            _ => {}
        }
        self.mode = after(self.mode, key);
        self.focus = match self.mode {
            Mode::Off => None,
            // A focused agent that is no longer shown gives way to the root.
            Mode::List | Mode::Open => {
                (self.focus.filter(|focus| roster.contains(focus))).or(roster.first().copied())
            }
        };
        None
    }

    fn mail_key(&mut self, key: Key, target: AgentId, roster: &[Item]) -> Option<Action> {
        match key {
            Key::Send => {
                self.mailing = None;
                let shown = roster.contains(&Item::Agent(target));
                shown.then_some(Action::Mail(target))
            }
            Key::Cancel => {
                self.mailing = None;
                None
            }
            Key::Up
            | Key::Down
            | Key::Enter
            | Key::Esc
            | Key::Stop
            | Key::Yes
            | Key::Other
            | Key::Click(_)
            | Key::Tab
            | Key::Jump
            | Key::Mail => None,
        }
    }

    /// A press on a row: the root takes the operator back to it; another
    /// agent is focused, and opened by a press on the focused one.
    fn click(&mut self, item: Item, roster: &[Item]) {
        if !roster.contains(&item) {
            return;
        }
        if item == Item::ROOT {
            *self = Picker::default();
        } else if self.mode == Mode::List && self.focus == Some(item) && item.agent().is_some() {
            self.mode = Mode::Open;
        } else {
            self.mode = if self.mode == Mode::Open {
                Mode::Open
            } else {
                Mode::List
            };
            self.focus = Some(item);
        }
    }

    /// The roster changed: with nothing left to show, the picker closes.
    /// True when it closed.
    pub fn settle(&mut self, roster: &[Item]) -> bool {
        if self.mode != Mode::Off && roster.is_empty() {
            *self = Picker::default();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests;

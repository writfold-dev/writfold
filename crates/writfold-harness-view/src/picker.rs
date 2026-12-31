//! The agent and background task picker: moving through the rows, opening
//! an agent's transcript or a task's output, stopping a child or task (#530, #950).
//!
//! A pure reducer: `(Picker, Key, roster) -> (Picker, Option<Action>)`.
//! Moving, opening and closing return no action, by type, and the engine
//! has no event for them, so the picker changes what the operator sees and
//! nothing any agent sees. The focus is an [`Item`] identity, never a row index:
//! rows that appear, fold or finish between a key and its handling never
//! move the target of a stop.
use crate::scene::Scene;
use writfold_harness::id::AgentId;

/// One focusable entry in the rows list under the status box (#530, #950).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Item {
    Agent(AgentId),
    Task(u64),
}

/// Where the operator's keys go.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    /// The prompt has the keys.
    Off,
    /// The agent/task rows have the keys.
    List,
    /// One agent's transcript or one task's output is open over the session.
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
    /// agent or task. Only `y` after it stops anything.
    Stop,
    /// `y` while a stop waits for its answer.
    Yes,
    /// Any other key while a stop waits: the target is kept.
    Other,
    /// A press on a row: focus it, open it if it is the focused one, or,
    /// on the root agent, go back to it.
    Click(Item),
    /// The next item, in an opened view.
    Tab,
    /// Ctrl+T: open a child's live transcript from anywhere, or move to
    /// the next child when one is open. Esc comes back.
    Jump,
    /// `m`, in the list and in an opened view: a message of mail for the
    /// focused child (#1804). Does nothing on the root agent or a background task.
    Mail,
    /// Enter, while a message of mail is being written: send it.
    Send,
    /// Esc, while a message of mail is being written: drop it.
    Cancel,
}

/// What the picker asks of the engine. The only way it reaches an agent or task.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    Stop(AgentId),
    StopTask(u64),
    /// Send the message just written to this agent, as the operator's.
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

/// The agents the rows show, in tree order (each child under its parent,
/// in spawn order), with their depth. Empty while no child is active: ended
/// and stopped children leave the live fleet strip immediately (#1906), and
/// the status line says enough.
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
    let mut visited = Vec::new();
    let mut stack: Vec<(AgentId, usize)> = (scene.agents.iter().rev())
        .filter(|row| row.parent.is_none())
        .map(|row| (row.agent, 0))
        .collect();
    while let Some((agent, depth)) = stack.pop() {
        if visited.contains(&agent) {
            continue;
        }
        visited.push(agent);
        let next_depth = if shown(agent) {
            out.push((agent, depth));
            depth.saturating_add(1)
        } else {
            depth
        };
        let kids = (scene.agents.iter().rev()).filter(|row| row.parent == Some(agent));
        stack.extend(kids.map(|row| (row.agent, next_depth)));
    }
    out
}

/// All items shown under the status line: agents in tree order followed by
/// visible background tasks (#950).
pub fn items(scene: &Scene) -> Vec<Item> {
    let mut out: Vec<Item> = roster(scene)
        .into_iter()
        .map(|(agent, _)| Item::Agent(agent))
        .collect();
    out.extend(scene.visible_tasks().into_iter().map(|t| Item::Task(t.id)));
    out
}

/// The picker's state: its mode and the focused item.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Picker {
    pub mode: Mode,
    pub focus: Option<Item>,
    /// The item a stop waits on, fixed by identity when `x` was pressed.
    pub confirm: Option<Item>,
    /// The agent a message of mail is for, fixed by identity at `m`.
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

fn root_item(roster: &[Item]) -> Option<Item> {
    roster
        .first()
        .copied()
        .filter(|item| matches!(item, Item::Agent(_)))
}

fn first_non_root(roster: &[Item]) -> Option<Item> {
    if root_item(roster).is_some() {
        roster.get(1).or(roster.first()).copied()
    } else {
        roster.first().copied()
    }
}

impl Picker {
    /// Take one key against the items now shown.
    pub fn key(&mut self, key: Key, roster: &[Item]) -> Option<Action> {
        if roster.is_empty() {
            *self = Picker::default();
            return None;
        }
        let at = self
            .focus
            .and_then(|focus| roster.iter().position(|item| *item == focus));
        let step = |by: isize| {
            let from = at.unwrap_or(0);
            let to = from
                .saturating_add_signed(by)
                .min(roster.len().saturating_sub(1));
            roster.get(to).copied()
        };
        if let Some(target) = self.mailing {
            return self.mail_key(key, target, roster);
        }
        if let Some(target) = self.confirm {
            match key {
                Key::Yes => {
                    self.confirm = None;
                    return roster.contains(&target).then_some(match target {
                        Item::Agent(id) => Action::Stop(id),
                        Item::Task(id) => Action::StopTask(id),
                    });
                }
                Key::Other | Key::Esc => {
                    self.confirm = None;
                    return None;
                }
                Key::Up | Key::Down if self.mode == Mode::List => {
                    self.confirm = None;
                }
                _ => return None,
            }
        }
        if let Key::Click(item) = key {
            self.click(item, roster);
            return None;
        }
        match (self.mode, key) {
            (Mode::Off, Key::Down) => self.focus = first_non_root(roster),
            (Mode::Off, Key::Jump) => self.focus = first_non_root(roster),
            (Mode::Open, Key::Jump) => self.jump_next(at, roster),
            (Mode::List, Key::Up) => self.focus = step(-1),
            (Mode::List, Key::Down) => self.focus = step(1),
            (Mode::Open, Key::Tab) => {
                let next = at.map_or(0, |at| {
                    at.saturating_add(1).checked_rem(roster.len()).unwrap_or(0)
                });
                self.focus = roster.get(next).copied();
            }
            (Mode::List | Mode::Open, Key::Stop) => {
                self.confirm = self.focus.filter(|item| roster.contains(item));
            }
            (Mode::List | Mode::Open, Key::Mail) => {
                // Only live child agents can be mailed: root, retired children and tasks ignore `m`.
                let root = root_item(roster);
                self.mailing = match self.focus.filter(|item| roster.contains(item)) {
                    Some(Item::Agent(id)) if root != Some(Item::Agent(id)) => Some(id),
                    _ => None,
                };
            }
            _ => {}
        }
        let was_open = self.mode == Mode::Open;
        self.mode = after(self.mode, key);
        self.focus = match self.mode {
            Mode::Off => None,
            Mode::Open if was_open => self.focus.or(roster.first().copied()),
            Mode::List | Mode::Open => {
                (self.focus.filter(|focus| roster.contains(focus))).or(roster.first().copied())
            }
        };
        None
    }

    fn jump_next(&mut self, at: Option<usize>, roster: &[Item]) {
        let start = usize::from(root_item(roster).is_some());
        if start >= roster.len() {
            self.focus = roster.first().copied();
            return;
        }
        let next = at.map_or(start, |at| at.saturating_add(1));
        let next = if next >= roster.len() { start } else { next };
        self.focus = roster.get(next).or(roster.first()).copied();
    }

    fn mail_key(&mut self, key: Key, target: AgentId, roster: &[Item]) -> Option<Action> {
        match key {
            Key::Send => {
                self.mailing = None;
                roster
                    .contains(&Item::Agent(target))
                    .then_some(Action::Mail(target))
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

    /// A press on a row: the root agent takes the operator back to it; another
    /// agent or a task is focused, and opened by a press on the focused one.
    fn click(&mut self, item: Item, roster: &[Item]) {
        if !roster.contains(&item) {
            return;
        }
        if root_item(roster) == Some(item) {
            *self = Picker::default();
        } else if self.mode == Mode::List && self.focus == Some(item) {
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

    /// The roster changed: with nothing left to show, the picker closes; if
    /// the focused row left the list while others remain, move focus to a live
    /// item (#1906). True when it closed.
    pub fn settle(&mut self, roster: &[Item]) -> bool {
        if self.mode != Mode::Off && roster.is_empty() {
            *self = Picker::default();
            return true;
        }
        if self.confirm.is_some_and(|target| !roster.contains(&target)) {
            self.confirm = None;
        }
        if self
            .mailing
            .is_some_and(|target| !roster.contains(&Item::Agent(target)))
        {
            self.mailing = None;
        }
        if self.mode == Mode::List
            && let Some(focus) = self.focus
            && !roster.contains(&focus)
        {
            self.focus = first_non_root(roster);
        }
        false
    }
}

#[cfg(test)]
mod tests;

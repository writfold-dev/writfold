//! Background tasks (#951, #1745, `proofs/Calculus/Task.lean`,
//! `docs/rfcs/2026-12-23-background-tasks.md`): whether a command may be
//! left running and with what, how it ends, when its end is said and when
//! it may wake the model. Nothing calls this yet. Starting and killing the
//! process, its output and the journal are the host's (tested, and
//! modelled in `spec/HarnessTask.tla`).
//!
//! Laws (each a theorem in `Calculus.Task`, linked by `*_implements`):
//! - `task_within_run`, `task_contained_or_open`, `task_tree_read_only`:
//!   a task reaches no more than its foreground `run`, contained unless in
//!   `open` (never uncontained by an answer or a cover), with only ignored
//!   folders writable when contained.
//! - `limits_hold`, `no_start_after_end`, `number_fresh`: at most the
//!   limits run, none starts for an ended agent or session, and a number
//!   is never used twice.
//! - `ends_once`, `stop_names_identity`, `only_own_or_below`,
//!   `limit_ends_at_limit`, `owner_end_ends`, `session_end_ends`,
//!   `no_output_after_end`: a task takes one end, of its own.
//! - `not_started_only_from_running`, `exit_after_not_started_changes_nothing`,
//!   `not_started_never_wakes`: a start that failed ends the task once, frees
//!   its place and wakes nobody.
//! - `told_once`, `orphan_told_to_parent`, `resumed_never_live`: an end is
//!   said once, and a task lost at a resume is never running or done.
//! - `wake_only_marked`, `free_wake_was_attended`, `wake_bounded`,
//!   `woken_turn_keeps_count`, `wake_off`, `wake_only_when_due`: only a
//!   marked task wakes, an uncounted wake was attended, and counted wakes
//!   stay within the bound.
//! - `operator_stop_never_wakes`: a task the operator stopped wakes nobody;
//!   its note goes with their next prompt.
//! - `running_never_saw`: what is read of a running task is no witness.
//! - `kind_blind` (#1745): the lifecycle carries a `Kind` parameter that no
//!   lifecycle law reads.
use super::approval::Mode;
use super::authority::{self, Bind, By, Effect, NoStart};
use super::receipt::Cover;
use crate::guard::Fact;
use alloc::vec::Vec;

/// The main agent. Every other agent has another number.
pub const MAIN: u64 = 0;

/// The most ignored folders a task may write.
pub const FOLDERS: usize = 16;

/// What kind of started work a handle tracks (#1745). No lifecycle law reads
/// this field, so children and questions share the same lifecycle.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Task,
    Child,
    Question,
}

/// Who stopped a task.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stopper {
    Agent(u64),
    Operator,
}

/// How a task ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum How {
    /// By itself. `whole` says its output was read to the end.
    Exit {
        code: i32,
        whole: bool,
    },
    Stopped(Stopper),
    OwnerEnded,
    SessionEnded,
    /// At the limit of its life.
    Limit,
    /// It was running when the process of the session ended.
    Lost,
    /// The host could not carry its start out: nothing ran.
    NotStarted,
}

/// Whether a task runs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Running,
    Ended(How),
}

/// One task of the session, as the journal holds it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Task {
    pub id: u64,
    pub owner: u64,
    pub kind: Kind,
    pub state: State,
    /// Its end has been said.
    pub told: bool,
    /// Started with `wake`: only a marked task may wake the model.
    pub marked: bool,
    /// Started in a turn the operator's prompt began: its wake is not counted.
    pub attended: bool,
}

/// Something that can end a task.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Event {
    /// The command exited. The host says so only once the output is at its
    /// end, or after a short wait with `whole` false.
    Exit {
        id: u64,
        code: i32,
        whole: bool,
    },
    /// A stop that `may` allowed. Decided before anything is killed.
    Stop {
        id: u64,
        by: Stopper,
    },
    OwnerEnded(u64),
    SessionEnded,
    /// The start could not be carried out: the line could not be written,
    /// or the process did not come up.
    NotStarted {
        id: u64,
    },
    /// How long the task has run, on a clock that does not jump.
    Clock {
        id: u64,
        ran: u64,
        limit: u64,
    },
}

/// The state `event` gives a running `task`.
fn after(task: Task, event: Event) -> State {
    match event {
        Event::Exit { id, code, whole } => {
            if id == task.id {
                State::Ended(How::Exit { code, whole })
            } else {
                State::Running
            }
        }
        Event::Stop { id, by } => {
            if id == task.id {
                State::Ended(How::Stopped(by))
            } else {
                State::Running
            }
        }
        Event::OwnerEnded(owner) => {
            if owner == task.owner {
                State::Ended(How::OwnerEnded)
            } else {
                State::Running
            }
        }
        Event::SessionEnded => State::Ended(How::SessionEnded),
        Event::NotStarted { id } => {
            if id == task.id {
                State::Ended(How::NotStarted)
            } else {
                State::Running
            }
        }
        Event::Clock { id, ran, limit } => {
            if id == task.id && ran >= limit {
                State::Ended(How::Limit)
            } else {
                State::Running
            }
        }
    }
}

/// The task after `event`. An ended task keeps its end.
pub fn apply(task: Task, event: Event) -> Task {
    match task.state {
        State::Ended(_) => task,
        State::Running => Task {
            id: task.id,
            owner: task.owner,
            kind: task.kind,
            state: after(task, event),
            told: task.told,
            marked: task.marked,
            attended: task.attended,
        },
    }
}

/// Whether output is still taken from the task.
pub fn takes(task: Task) -> bool {
    match task.state {
        State::Running => true,
        State::Ended(_) => false,
    }
}

/// Whether `actor` may read, wait for or stop a task of `owner`, whose
/// ancestors are `above`.
pub fn may(actor: u64, owner: u64, above: &[u64]) -> bool {
    let mut found = actor == owner;
    let mut index = 0;
    while index < above.len() {
        if above[index] == actor {
            found = true;
        }
        index += 1;
    }
    found
}

/// How many tasks may run at once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Limits {
    pub session: usize,
    pub agent: usize,
}

/// Where a start happens.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Place {
    pub owner: u64,
    pub owner_live: bool,
    pub session_live: bool,
    pub limits: Limits,
}

/// Why a task may not start.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Refusal {
    /// A `run` of the command is refused too.
    Run(NoStart),
    /// A task leaves the sandbox only in `open` mode, never by an answer or cover.
    Outside,
    /// A named folder asked for writing.
    Writes,
    OwnerEnded,
    SessionEnded,
    SessionFull,
    AgentFull,
    NoNumber,
}

/// The kernel's answer to one start.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Launch {
    Started {
        id: u64,
        /// Whether the task runs inside the sandbox. False only in `open`.
        contained: bool,
        /// The ignored folders it may write when contained. The tree is read-only.
        writable: Vec<u64>,
        network: bool,
    },
    Refused(Refusal),
}

/// A limit a project file may lower and never raise.
pub fn lower(project: Option<usize>, operator: usize) -> usize {
    match project {
        Some(limit) if limit < operator => limit,
        _ => operator,
    }
}

/// Whether any bound folder is asked for writing.
fn writes(binds: &[Bind]) -> bool {
    let mut found = false;
    let mut index = 0;
    while index < binds.len() {
        let bind = &binds[index];
        if bind.write {
            found = true;
        }
        index += 1;
    }
    found
}

/// How many tasks run, and how many of them are `owner`'s.
fn running(roster: &[Task], owner: u64) -> (usize, usize) {
    let mut all = 0;
    let mut own = 0;
    let mut index = 0;
    while index < roster.len() {
        let task = roster[index];
        if takes(task) {
            all += 1;
            if task.owner == owner {
                own += 1;
            }
        }
        index += 1;
    }
    (all, own)
}

/// The highest number the session has used.
fn highest(roster: &[Task]) -> u64 {
    let mut highest = 0;
    let mut index = 0;
    while index < roster.len() {
        if roster[index].id > highest {
            highest = roster[index].id;
        }
        index += 1;
    }
    highest
}

/// The first `FOLDERS` of the ignored folders.
fn first(ignored: &[u64]) -> Vec<u64> {
    let mut taken = Vec::new();
    let mut index = 0;
    while index < ignored.len() && index < FOLDERS {
        taken.push(ignored[index]);
        index += 1;
    }
    taken
}

/// Whether a command may be left running, judged over the permit of #1352
/// (`authority::binds`). `held` are the effects the permit holds, `free_by`
/// is who granted the free run (only `Mode::Open` starts a task outside the
/// sandbox), `ignored` are the top-level folders Git ignores, and `roster`
/// is every task the session has had.
pub fn start(
    held: &[Effect],
    free_by: Option<By>,
    contained: Fact,
    ignored: &[u64],
    roster: &[Task],
    place: Place,
) -> Launch {
    let (is_contained, write, network) = match authority::binds(held, contained) {
        authority::Start::Refused(why) => return Launch::Refused(Refusal::Run(why)),
        authority::Start::Free => {
            if matches!(free_by, Some(By::Mode(Mode::Open))) {
                (false, false, true)
            } else {
                return Launch::Refused(Refusal::Outside);
            }
        }
        authority::Start::Contained {
            write,
            network,
            binds,
        } => {
            if writes(&binds) {
                return Launch::Refused(Refusal::Writes);
            }
            (true, write, network)
        }
    };
    if !place.session_live {
        return Launch::Refused(Refusal::SessionEnded);
    }
    if !place.owner_live {
        return Launch::Refused(Refusal::OwnerEnded);
    }
    let (all, own) = running(roster, place.owner);
    if all >= place.limits.session {
        return Launch::Refused(Refusal::SessionFull);
    }
    if own >= place.limits.agent {
        return Launch::Refused(Refusal::AgentFull);
    }
    let last = highest(roster);
    if last == u64::MAX {
        return Launch::Refused(Refusal::NoNumber);
    }
    let writable = if is_contained && write {
        first(ignored)
    } else {
        Vec::new()
    };
    Launch::Started {
        id: last + 1,
        contained: is_contained,
        writable,
        network,
    }
}

/// Whether the task's end is to be said to `reader`: it ended, it is
/// theirs, and it has not been said.
pub fn due(task: Task, reader: u64) -> bool {
    !takes(task) && !task.told && task.owner == reader
}

/// The task after `reader` was told of it: in a note, by the result of
/// their own `stop` or `wait`, or, for an agent that ends, in its spawn
/// result.
pub fn noted(task: Task, reader: u64) -> Task {
    Task {
        told: task.told || due(task, reader),
        ..task
    }
}

/// The task as a resumed session finds it: what still ran is lost, and an
/// agent that is gone leaves its untold ends to the main agent.
pub fn resumed(task: Task, owner_live: bool) -> Task {
    let owner = if owner_live { task.owner } else { MAIN };
    let state = match task.state {
        State::Ended(how) => State::Ended(how),
        State::Running => State::Ended(How::Lost),
    };
    Task {
        owner,
        state,
        ..task
    }
}

/// What is read of a task covers: nothing is known whole while it runs.
pub fn cover(task: Task, run: Cover) -> Cover {
    if takes(task) { Cover::Unknown } else { run }
}

/// Who is at the other end of the session.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Sitting {
    /// The operator types at a terminal.
    Terminal,
    /// A program sends the prompts.
    Driven,
    /// One prompt, or a pipe.
    Headless,
}

/// How the last turn ended.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Last {
    ByItself,
    Stopped,
    Failed,
}

/// What a wake is judged on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Quiet {
    pub sitting: Sitting,
    pub idle: bool,
    pub last: Last,
    /// Counted wakes since the operator's last prompt.
    pub wakes: u32,
    pub limit: u32,
    /// `[tasks] wake`, as `waking` reads it.
    pub on: bool,
}

/// Whether waking is on: a project file can turn it off and not on.
pub fn waking(project: bool, operator: bool) -> bool {
    project && operator
}

/// Whether a wake for this task counts against the wake limit: attended
/// waits (started in a turn the operator's prompt began) are free.
pub fn counts_wake(task: Task) -> bool {
    !task.attended
}

/// Whether this task's end may wake the model.
pub fn wakes(task: Task, quiet: Quiet) -> bool {
    let terminal = match quiet.sitting {
        Sitting::Terminal => true,
        Sitting::Driven | Sitting::Headless => false,
    };
    let finished = match quiet.last {
        Last::ByItself => true,
        Last::Stopped | Last::Failed => false,
    };
    // The call that asked is told that nothing ran, and the operator knows
    // what they stopped: no turn is started for either.
    let calls = match task.state {
        State::Ended(How::NotStarted) => false,
        State::Ended(How::Stopped(Stopper::Operator)) => false,
        State::Ended(_) | State::Running => true,
    };
    quiet.on
        && terminal
        && quiet.idle
        && finished
        && task.marked
        && (task.attended || quiet.wakes < quiet.limit)
        && due(task, MAIN)
        && calls
}

/// The count of wakes as a turn begins: the operator's prompt resets it;
/// a woken turn raises it only when at least one waking task was started
/// unattended (in a woken turn).
pub fn counted(wakes: u32, by_operator: bool, any_unattended: bool) -> u32 {
    if by_operator {
        0
    } else if any_unattended && wakes < u32::MAX {
        wakes + 1
    } else {
        wakes
    }
}

/// Unified wake bound per operator prompt across all non-person sources (#1840).
pub const WAKE_BOUND: u32 = 3;

/// Which non-person source is trying to wake the main agent (#1840).
/// All three draw on the single wake counter (`WAKE_BOUND = 3`).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WakeSource {
    /// A marked background task ended.
    MarkedTask,
    /// A child turn handed over to the session ended.
    HandedOver,
    /// An outside program message arrived where the operator's file lets it wake.
    OutsideMail,
}

/// Whether any non-person wake source may start a turn of the main agent
/// under the single wake counter (#1840): requires `enabled`, an `idle` main
/// agent, `last == Last::ByItself` (never after operator stopped or failed),
/// and `wakes < limit`.
pub fn can_wake_any(
    _source: WakeSource,
    enabled: bool,
    idle: bool,
    last: Last,
    wakes: u32,
    limit: u32,
) -> bool {
    let finished = match last {
        Last::ByItself => true,
        Last::Stopped | Last::Failed => false,
    };
    enabled && idle && finished && wakes < limit
}

/// Advance the single wake counter after a non-person wake, or reset it to 0
/// on the operator's next prompt (#1840).
pub fn step_wake(wakes: u32, by_operator: bool, woke: bool) -> u32 {
    if by_operator {
        0
    } else if woke && wakes < u32::MAX {
        wakes + 1
    } else {
        wakes
    }
}

#[cfg(test)]
mod tests;

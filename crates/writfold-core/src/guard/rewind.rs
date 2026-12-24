//! What a rewind takes back (#1193): the credit of the lines an actor
//! recorded from the turn it goes back to. The caller reads the ledger,
//! keeps one actor's lines and classifies them (tested); this decides.
//!
//! It only ever takes: a line once taken back stays taken, whatever is
//! appended (`never_returns`, `proofs/Calculus/Rewind.lean`, not yet
//! built). What a session owes is read without it: a rewound write is
//! still in the tree.
use alloc::vec::Vec;

/// One of an actor's ledger lines, as far as a rewind cares.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    /// A line that may be credit.
    Line,
    /// A turn opened: `number` is never given twice, `at` is the prompt's
    /// place in the conversation, which a rewind frees for the next one.
    Mark { number: u64, at: u64 },
    /// A rewind to before the turn whose mark has this number; `None` when
    /// no mark names it, and then everything before is taken back.
    Rewind(Option<u64>),
}

/// Whether `step` is the mark with this number.
fn numbered(step: Step, number: u64) -> bool {
    match step {
        Step::Mark { number: found, .. } => found == number,
        Step::Line | Step::Rewind(_) => false,
    }
}

/// Whether `step` is a mark for prompt `at`.
fn placed(step: Step, at: u64) -> bool {
    match step {
        Step::Mark { at: found, .. } => found == at,
        Step::Line | Step::Rewind(_) => false,
    }
}

/// The first mark still held that carries `number`; the start when none
/// does.
fn marked(steps: &[Step], held: &[bool], number: u64) -> usize {
    let mut index = 0;
    while index < held.len()
        && index < steps.len()
        && !(held[index] && numbered(steps[index], number))
    {
        index += 1;
    }
    if index < held.len() && index < steps.len() {
        index
    } else {
        0
    }
}

/// `held`, with everything from `from` on taken back.
fn taken(held: &[bool], from: usize) -> Vec<bool> {
    let mut left = Vec::new();
    let mut index = 0;
    while index < held.len() {
        left.push(index < from && held[index]);
        index += 1;
    }
    left
}

/// `held` for the steps before `step`, and then for it.
fn read(steps: &[Step], mut held: Vec<bool>, step: Step) -> Vec<bool> {
    match step {
        Step::Line | Step::Mark { .. } => {
            held.push(true);
            held
        }
        Step::Rewind(number) => {
            let from = match number {
                Some(number) => marked(steps, &held, number),
                None => 0,
            };
            let mut left = taken(&held, from);
            left.push(false);
            left
        }
    }
}

/// For each step, whether no rewind took it back.
pub fn held(steps: &[Step]) -> Vec<bool> {
    let mut held = Vec::new();
    let mut index = 0;
    while index < steps.len() {
        held = read(steps, held, steps[index]);
        index += 1;
    }
    held
}

/// The number a rewind to prompt `at` names: that of the first mark still
/// held for it.
pub fn named(steps: &[Step], at: u64) -> Option<u64> {
    let held = held(steps);
    let mut index = 0;
    while index < steps.len() && index < held.len() && !(held[index] && placed(steps[index], at)) {
        index += 1;
    }
    if index < steps.len() && index < held.len() {
        number_of(steps[index])
    } else {
        None
    }
}

/// A mark's number.
fn number_of(step: Step) -> Option<u64> {
    match step {
        Step::Mark { number, .. } => Some(number),
        Step::Line | Step::Rewind(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Step, held, named};
    use alloc::vec::Vec;

    /// The ledger beside the conversation it reports.
    #[derive(Clone, Default)]
    struct World {
        steps: Vec<Step>,
        /// The ledger places the conversation holds.
        holds: Vec<usize>,
        /// Each prompt of the conversation: the ledger's length before it.
        prompts: Vec<usize>,
        marks: u64,
    }

    impl World {
        fn line(&mut self) {
            self.holds.push(self.steps.len());
            self.steps.push(Step::Line);
        }

        /// `written` is false when the mark's line was lost.
        fn prompt(&mut self, written: bool) {
            self.prompts.push(self.steps.len());
            if written {
                self.marks += 1;
                self.steps.push(Step::Mark {
                    number: self.marks,
                    at: self.prompts.len() as u64 - 1,
                });
            }
        }

        /// A prompt its site refused: a mark and no prompt.
        fn refused(&mut self) {
            self.marks += 1;
            self.steps.push(Step::Mark {
                number: self.marks,
                at: self.prompts.len() as u64,
            });
        }

        /// A context cut: the reads leave, the prompts stay. Its own ledger
        /// line ends their credit, which is not this kernel's to decide.
        fn cut(&mut self) {
            self.holds.clear();
        }

        /// `done` is false when the process died after the line.
        fn rewind(&mut self, to: usize, done: bool) {
            let number = named(&self.steps, to as u64);
            self.steps.push(Step::Rewind(number));
            if done {
                let from = self.prompts[to];
                self.holds.retain(|at| *at < from);
                self.prompts.truncate(to);
            }
        }
    }

    fn check(world: &World, left: usize) {
        let now = held(&world.steps);
        if left == 0 {
            return;
        }
        let mut next = Vec::new();
        let mut one = world.clone();
        one.line();
        next.push(one);
        for written in [true, false] {
            let mut one = world.clone();
            one.prompt(written);
            next.push(one);
        }
        for to in 0..world.prompts.len() {
            for done in [true, false] {
                let mut one = world.clone();
                one.rewind(to, done);
                next.push(one);
            }
        }
        for one in next {
            let after = held(&one.steps);
            assert!(
                (0..now.len()).all(|at| now[at] || !after[at]),
                "a line came back: {:?}",
                one.steps
            );
            check(&one, left - 1);
        }
    }

    /// Every line still credited is one the conversation holds.
    fn holds_what_it_credits(world: &World, left: usize) {
        let now = held(&world.steps);
        for (at, step) in world.steps.iter().enumerate() {
            assert!(
                !(*step == Step::Line && now[at]) || world.holds.contains(&at),
                "credited and not held: {:?}",
                world.steps
            );
        }
        if left == 0 {
            return;
        }
        let mut one = world.clone();
        one.line();
        holds_what_it_credits(&one, left - 1);
        let mut one = world.clone();
        one.refused();
        holds_what_it_credits(&one, left - 1);
        for written in [true, false] {
            let mut one = world.clone();
            one.prompt(written);
            holds_what_it_credits(&one, left - 1);
        }
        for to in 0..world.prompts.len() {
            for done in [true, false] {
                let mut one = world.clone();
                one.rewind(to, done);
                holds_what_it_credits(&one, left - 1);
            }
        }
    }

    #[test]
    fn credit_is_held_after_any_rewinds() {
        holds_what_it_credits(&World::default(), 7);
    }

    #[test]
    fn a_line_taken_back_never_returns() {
        check(&World::default(), 6);
    }

    #[test]
    fn a_number_names_one_turn_after_two_rewinds() {
        let mut world = World::default();
        world.prompt(true);
        world.line();
        world.rewind(0, true);
        world.prompt(true);
        world.line();
        assert_eq!(named(&world.steps, 0), Some(2));
        world.cut();
        world.rewind(0, true);
        world.prompt(true);
        assert_eq!(named(&world.steps, 0), Some(3));
        assert_eq!(
            held(&world.steps),
            [false, false, false, false, false, false, true]
        );
    }
}

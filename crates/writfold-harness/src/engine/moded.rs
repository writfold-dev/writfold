//! The session's mode (#1297): which of the four it is in, and who may
//! change it. The deciding is Core's proved `native::mode`; what a mode
//! asks is `approval::standing`'s.
//!
//! Only the host makes [`Event::Mode`](crate::event::Event::Mode) and
//! [`Event::AllowOpen`](crate::event::Event::AllowOpen), from the operator's
//! keys, command and box, so no model, tool, child, project or message can
//! switch. A switch answers no waiting request and stops no running call:
//! a call keeps the mode it was judged in.
use super::Engine;
use crate::event::{Command, Event, ModeShown, View};
use crate::turn::Phase;
use writfold_core::native::approval::Mode;
use writfold_core::native::mode::{self, Asker, Turned};

fn named(mode: Mode) -> &'static str {
    match mode {
        Mode::Confirm => "confirm",
        Mode::Auto => "auto",
        Mode::Flow => "flow",
        Mode::Open => "open",
    }
}

impl Engine {
    /// The mode in force.
    pub fn mode(&self) -> Mode {
        self.mode.unwrap_or(Mode::Auto)
    }

    /// The mode as the presentation shows it.
    pub fn mode_shown(&self) -> ModeShown {
        ModeShown {
            mode: self.mode(),
            cycle: self.open_unlocked(),
            ceiling: self.standings.modes.ceiling,
        }
    }

    fn open_unlocked(&self) -> bool {
        mode::in_cycle(self.open_allowed, self.standings.modes.kept)
    }

    /// A sitting's configuration has arrived: the mode it starts or goes on
    /// in. An allowance of open given in an earlier sitting ends here.
    pub(super) fn sat(&mut self) {
        let set = self.standings.modes;
        let in_force = if set.resumed {
            mode::resume(self.mode(), set.flag, set.ceiling)
        } else {
            mode::start(set.flag, set.file, set.ceiling)
        };
        // A flag above the ceiling never reaches here: the host refuses the
        // start. Were one to, the session is no looser than auto.
        let least = mode::stricter(Mode::Auto, set.ceiling);
        self.mode = Some(in_force.unwrap_or(least));
        self.open_allowed = set.flag == Some(Mode::Open);
    }

    /// Why a sitting that looks as if it should be open is not: a file may
    /// not start one, and a resume never keeps it.
    fn not_open(&self, was: Mode) -> Option<&'static str> {
        let set = self.standings.modes;
        if self.mode() == Mode::Open || set.flag.is_some() {
            return None;
        }
        if set.resumed {
            return (was == Mode::Open)
                .then_some("was open; now auto. `/mode open` asks for it again");
        }
        (set.file == Some(Mode::Open)).then_some(
            "in auto: your file says start = \"open\", and open is only ever asked for. Type `/mode open`, or start with `--open`",
        )
    }

    /// The host's configuration of this sitting.
    pub(super) fn configured(&mut self, setup: crate::event::Setup, out: &mut Vec<Command>) {
        let was = self.mode();
        self.configure(setup);
        out.push(Command::Show(View::Mode(self.mode_shown())));
        if let Some(why) = self.not_open(was) {
            out.push(Command::Show(View::Notice {
                agent: crate::id::AgentId::MAIN,
                text: why.to_owned(),
            }));
        }
    }

    /// One of the operator's two events of the mode.
    pub(super) fn switched(&mut self, event: Event, out: &mut Vec<Command>) {
        if let Event::Mode(mode) = event {
            self.set_mode(mode, out);
        } else if let Event::AllowOpen { keep } = event {
            self.allow_open(keep, out);
        }
    }

    /// The call at `pos` of `agent`'s batch is judged now, in this mode.
    pub(super) fn judged_in(&mut self, agent: crate::id::AgentId, pos: usize, phase: Phase) {
        if !matches!(phase, Phase::Judging(..)) {
            return;
        }
        let open = self.mode() == Mode::Open;
        let held = self
            .agents
            .get_mut(&agent)
            .and_then(|state| state.calls.get_mut(pos));
        if let Some(held) = held {
            held.open = open;
        }
    }

    /// The operator's switch.
    fn set_mode(&mut self, wanted: Mode, out: &mut Vec<Command>) {
        let ceiling = self.standings.modes.ceiling;
        let unlocked = self.open_unlocked();
        match mode::switch(wanted, Asker::Command, unlocked, None, ceiling) {
            Turned::To(to) => self.mode = Some(to),
            // The host shows the box and sends the yes first; a switch to
            // open without one changes nothing.
            Turned::Box | Turned::Declined | Turned::NotTheOperator => {}
            Turned::AboveCeiling => out.push(Command::Show(View::Notice {
                agent: crate::id::AgentId::MAIN,
                text: format!("this project allows at most {}", named(ceiling)),
            })),
        }
        out.push(Command::Show(View::Mode(self.mode_shown())));
    }

    /// The operator said yes in the box that says what open means.
    fn allow_open(&mut self, keep: bool, out: &mut Vec<Command>) {
        self.open_allowed = true;
        self.standings.modes.kept |= keep;
        out.push(Command::Show(View::Mode(self.mode_shown())));
    }
}

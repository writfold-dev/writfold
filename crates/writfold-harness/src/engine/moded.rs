//! The session's mode (#1297): which of the four it is in, and who may
//! change it. The deciding is Core's proved `native::mode`; what a mode
//! asks is `approval::standing`'s.
//!
//! Only the host makes [`Event::Mode`](crate::event::Event::Mode) and
//! [`Event::AllowOpen`](crate::event::Event::AllowOpen), from the operator's
//! keys, command and box, so no model, tool, child, project or message can
//! switch. A switch answers no waiting request and stops no running call; a
//! call that has not started is judged again in the mode it starts in.
use super::Engine;
use crate::event::{Command, Event, ModeShown, Released, View};
use crate::id::AgentId;
use crate::site::{Origin, Ruling, Verdict};
use crate::standings::Reach;
use writfold_core::native::approval::Mode;
use writfold_core::native::approval::Standing;
use writfold_core::native::mode::{self, Asker, Turned};

/// What a switch to `mode` changes for the model.
fn news(mode: Mode, open_kept: bool) -> &'static str {
    match mode {
        Mode::Confirm => {
            "the operator switched to confirm: every edit and every writing command is asked of the operator from now on"
        }
        Mode::Auto => {
            "the operator switched to auto: commands run in the sandbox, and what reaches beyond the work tree is asked of the operator"
        }
        Mode::Flow => {
            "the operator switched to flow: commands run in the sandbox, the network is asked once a session, and a commit of the work tree is not asked"
        }
        Mode::Open if open_kept => {
            "the operator switched to open: nothing is asked, and commands stay in the sandbox, as a harness file says"
        }
        Mode::Open => {
            "the operator switched to open: commands now run as the operator, with no sandbox"
        }
    }
}

pub(super) fn named(mode: Mode) -> &'static str {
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
            open_kept: self.open_kept(),
            network: self.mode() == Mode::Flow
                && (self.network_kept() || self.stands(Reach::Network) == Standing::Held),
        }
    }

    /// Open asks nobody, and lets a rule's question through. What is owed
    /// and was put to the operator as a question stays refused (#1692).
    pub(super) fn owed_in_open(&self, verdict: &Verdict) -> Option<Verdict> {
        let asked = verdict.decision == Ruling::Ask(Origin::Owed);
        (asked && self.mode() == Mode::Open).then(|| Verdict {
            decision: Ruling::Deny,
            ..verdict.clone()
        })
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
        let setup_resumed = setup.standings.modes.resumed;
        self.configure(setup);
        if setup_resumed {
            self.switched_from(was);
        }
        out.push(Command::Show(View::Mode(self.mode_shown())));
        if let Some(why) = self.not_open(was) {
            out.push(Command::Show(View::Notice {
                agent: AgentId::MAIN,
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

    /// The operator's switch.
    fn set_mode(&mut self, wanted: Mode, out: &mut Vec<Command>) {
        let ceiling = self.standings.modes.ceiling;
        let unlocked = self.open_unlocked();
        let was = self.mode();
        match mode::switch(wanted, Asker::Command, unlocked, None, ceiling) {
            Turned::To(to) => self.mode = Some(to),
            // The host shows the box and sends the yes first; a switch to
            // open without one changes nothing.
            Turned::Box | Turned::Declined | Turned::NotTheOperator => {}
            Turned::AboveCeiling => out.push(Command::Show(View::Notice {
                agent: AgentId::MAIN,
                text: format!("this project allows at most {}", named(ceiling)),
            })),
        }
        self.switched_from(was);
        out.push(Command::Show(View::Mode(self.mode_shown())));
    }

    /// The model knew `was`; it is told of the mode with its next request.
    fn switched_from(&mut self, was: Mode) {
        if was != self.mode() {
            self.mode_known.get_or_insert(was);
        }
    }

    /// Tell the main agent's model of a mode it does not know (#1583), once
    /// however often the operator went round.
    pub(super) fn tell_mode(&mut self, agent: AgentId, out: &mut Vec<Command>) {
        if agent != AgentId::MAIN {
            return;
        }
        let known = self.mode_known.take();
        if known.is_none_or(|known| known == self.mode()) {
            return;
        }
        let text = news(self.mode(), self.open_kept()).to_owned();
        let source = "mode".to_owned();
        if let Some(state) = self.agents.get_mut(&agent) {
            state.released.push(Released::Note {
                source: source.clone(),
                text: text.clone(),
            });
            out.push(Command::Show(View::Injected {
                agent,
                source,
                text,
            }));
        }
    }

    /// The operator said yes in the box that says what open means.
    fn allow_open(&mut self, keep: bool, out: &mut Vec<Command>) {
        self.open_allowed = true;
        self.standings.modes.kept |= keep;
        out.push(Command::Show(View::Mode(self.mode_shown())));
    }
}

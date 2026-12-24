//! The mode as a presentation holds it (#1297): the engine's word, the rows
//! that say a change of it, and where Shift+Tab goes.
use super::Scene;
use writfold_harness::event::{Mode, ModeShown, mode_within, next_mode};

/// What the row and the box of open say it gives up.
pub const OPEN_MEANS: &str = "commands run as you, with your files, network and sign-ins. No way back: changes to files stay; rewind takes back the conversation only. What a rule denies and what a file turns off is still refused.";

impl Scene {
    /// The mode in force; auto until the engine says.
    pub fn mode_in_force(&self) -> Mode {
        self.mode.map_or(Mode::Auto, |shown| shown.mode)
    }

    /// The loosest mode this sitting may be in.
    pub fn mode_ceiling(&self) -> Mode {
        self.mode.map_or(Mode::Open, |shown| shown.ceiling)
    }

    /// Whether open is one of Shift+Tab's stops.
    pub fn open_in_cycle(&self) -> bool {
        self.mode.is_some_and(|shown| shown.cycle)
    }

    /// The engine's word on the mode. A switch that changes it says what a
    /// reader has to know: what open gives up, why Shift+Tab went round
    /// early, and how open is reached where no key does.
    pub(super) fn moded(&mut self, shown: ModeShown) {
        let before = self.mode_in_force();
        self.mode = Some(shown);
        if shown.mode == before {
            return;
        }
        let ceiling = shown.ceiling;
        match shown.mode {
            Mode::Open => self.note(&format!("OPEN: {OPEN_MEANS}")),
            Mode::Confirm if before == ceiling && !mode_within(Mode::Flow, ceiling) => {
                self.note(&format!("this project allows at most {}", word(ceiling)));
            }
            Mode::Flow if !shown.cycle && mode_within(Mode::Open, ceiling) => {
                self.note("`/mode open` turns the sandbox off and asks nothing");
            }
            Mode::Confirm | Mode::Auto | Mode::Flow => {}
        }
    }

    /// Where Shift+Tab goes.
    pub fn mode_to_switch_to(&self) -> Mode {
        next_mode(
            self.mode_in_force(),
            self.open_in_cycle(),
            self.mode_ceiling(),
        )
    }
}

/// The mode a typed name says.
pub fn named(name: &str) -> Option<Mode> {
    [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open]
        .into_iter()
        .find(|mode| word(*mode) == name)
}

/// A mode's name, as it is typed.
pub fn word(mode: Mode) -> &'static str {
    match mode {
        Mode::Confirm => "confirm",
        Mode::Auto => "auto",
        Mode::Flow => "flow",
        Mode::Open => "open",
    }
}

//! The mode as a presentation holds it (#1297): the engine's word, the rows
//! that say a change of it, and where Shift+Tab goes.
use super::Scene;
use writfold_harness::event::{Mode, ModeShown, mode_within, next_mode};

/// What the row and the box of open say it gives up.
const OPEN_MEANS: &str = "commands run as you, with your files, network and sign-ins. No way back: changes to files stay; rewind takes back the conversation only. What a rule denies and what a file turns off is still refused.";

/// The same where a file keeps commands in the sandbox.
const OPEN_KEPT: &str = "nothing is asked, but commands stay in the sandbox: a file turns off something a free command could do. No way back: changes to files stay; rewind takes back the conversation only.";

/// What open gives up, as the engine has it here.
pub fn open_means(kept: bool) -> &'static str {
    if kept { OPEN_KEPT } else { OPEN_MEANS }
}

/// What open is, in a few words.
pub fn open_head(kept: bool) -> &'static str {
    if kept {
        "sandboxed, nothing is asked"
    } else {
        "no sandbox, nothing is asked"
    }
}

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

    /// Whether open would keep commands in the sandbox here.
    pub fn open_kept(&self) -> bool {
        self.mode.is_some_and(|shown| shown.open_kept)
    }

    /// Whether commands have the network while the mode asks to leave the
    /// sandbox.
    pub fn network_on(&self) -> bool {
        self.mode.is_some_and(|shown| shown.network)
    }

    /// The engine's word on the mode. A switch that changes it says what a
    /// reader has to know: what open gives up, why Shift+Tab went round
    /// early, and how open is reached where no key does.
    pub(super) fn moded(&mut self, shown: ModeShown) {
        let before = self.mode_in_force();
        self.mode = Some(shown);
        // One switch is answered: with none left, the mode in force is where
        // the next press counts from.
        let counted = self.switching.get();
        self.switching.set(
            counted.and_then(|(to, left)| left.checked_sub(1).filter(|n| *n > 0).map(|n| (to, n))),
        );
        if shown.mode == before {
            return;
        }
        let ceiling = shown.ceiling;
        match shown.mode {
            Mode::Open => self.note(&format!("OPEN: {}", open_means(shown.open_kept))),
            Mode::Confirm if before == ceiling && !mode_within(Mode::Flow, ceiling) => {
                self.note(&format!("this project allows at most {}", word(ceiling)));
            }
            Mode::Flow if !shown.cycle && mode_within(Mode::Open, ceiling) => {
                self.note(match shown.open_kept {
                    true => "`/mode open` asks nothing; commands stay in the sandbox",
                    false => "`/mode open` turns the sandbox off and asks nothing",
                });
            }
            Mode::Confirm | Mode::Auto | Mode::Flow => {}
        }
    }

    /// Where this press of Shift+Tab goes: a step on from the mode last
    /// asked for while its answer is on the way, from the one in force
    /// otherwise (#1358). The press is counted as sent.
    pub fn mode_to_switch_to(&self) -> Mode {
        let (from, left) = self.switching.get().unwrap_or((self.mode_in_force(), 0));
        let to = next_mode(from, self.open_in_cycle(), self.mode_ceiling());
        self.switching.set(Some((to, left.saturating_add(1))));
        to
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

#[cfg(test)]
mod tests {
    use super::{Mode, ModeShown, Scene};

    fn in_force(mode: Mode) -> ModeShown {
        ModeShown {
            mode,
            ceiling: Mode::Open,
            cycle: false,
            open_kept: false,
            network: false,
        }
    }

    /// #1358: two presses before the first answer are two steps.
    #[test]
    fn two_quick_presses_are_two_steps() {
        let mut scene = Scene::default();
        scene.moded(in_force(Mode::Confirm));
        assert_eq!(scene.mode_to_switch_to(), Mode::Auto);
        assert_eq!(scene.mode_to_switch_to(), Mode::Flow);
        // The first answer does not take the count back a step.
        scene.moded(in_force(Mode::Auto));
        assert_eq!(scene.mode_to_switch_to(), Mode::Confirm);
        scene.moded(in_force(Mode::Flow));
        scene.moded(in_force(Mode::Confirm));
        // All answered: the mode in force is what counts, whoever set it.
        scene.moded(in_force(Mode::Flow));
        assert_eq!(scene.mode_to_switch_to(), Mode::Confirm);
    }
}

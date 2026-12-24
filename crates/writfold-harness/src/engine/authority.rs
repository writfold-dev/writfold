//! The session's one authority (#1350): what the files and the mode say, as
//! Core's statements, and what each thing a call reaches for is under them.
//! The first step of the wiring: the files' words are the merged standings,
//! and session answers are still read where they were.
use super::Engine;
use crate::standings::Reach;
use writfold_core::guard::Decision;
use writfold_core::native::approval::Standing;
use writfold_core::native::authority::{self, Act, At, Effect, Far, Name, Said, Scope, Word};

/// Every reach a harness file gives a word to.
const DECLARED: [Reach; 8] = [
    Reach::Change,
    Reach::Network,
    Reach::Folders,
    Reach::Outside,
    Reach::Deliver,
    Reach::Publish,
    Reach::Commit,
    Reach::Web,
];

/// What a reach does, and to what.
fn done(reach: Reach) -> (Act, At) {
    match reach {
        Reach::Observe => (Act::Read, At::Tree),
        Reach::Change => (Act::Write, At::Tree),
        Reach::Network => (Act::Reach, At::Beyond),
        Reach::Web => (Act::Fetch, At::Beyond),
        Reach::Folders => (Act::Read, At::Beyond),
        Reach::Outside => (Act::Run, At::Guarded),
        Reach::Deliver => (Act::Deliver, At::Tree),
        Reach::Publish => (Act::Publish, At::Tree),
        Reach::Commit => (Act::Commit, At::Tree),
    }
}

fn effect(reach: Reach) -> Effect {
    let (act, at) = done(reach);
    Effect {
        act,
        at,
        name: Vec::new(),
        call: 0,
    }
}

/// A file's word about everything one reach does: from where the reach
/// lies outwards, so that a word about folders says nothing of reading the
/// tree. A word about publishing is one about pushing too.
fn said(reach: Reach, standing: Standing) -> Vec<Said> {
    let (act, at) = done(reach);
    let word = match standing {
        Standing::Held => Word::Hold,
        Standing::Ask => Word::Ask,
        Standing::Off => Word::No,
    };
    let acts = match act {
        Act::Publish => vec![Act::Publish, Act::Push],
        act => vec![act],
    };
    let one = |act| {
        let scope = Scope {
            act: Some(act),
            lo: authority::far(act, at),
            hi: Far::Reserved,
            name: Name::Any,
            call: None,
        };
        authority::own_file(word, scope)
    };
    acts.into_iter().map(one).collect()
}

impl Engine {
    /// Everything said about what the session may do.
    pub(super) fn authority(&self) -> Vec<Said> {
        let mut all = vec![authority::reserved()];
        let files = DECLARED.into_iter();
        all.extend(files.flat_map(|reach| said(reach, self.standings.declared(reach))));
        all.extend(authority::mode(self.mode()));
        all
    }

    /// How `reach` stands now.
    pub(super) fn stands(&self, reach: Reach) -> Standing {
        let decided = authority::decide(&self.authority(), &effect(reach), true, true);
        match decided.word {
            Decision::Pass => Standing::Held,
            Decision::Ask => Standing::Ask,
            Decision::Deny => Standing::Off,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::standings::Standings;
    use writfold_core::native::approval::{self, Mode};

    /// On every mode, reach and word of a file the one authority says what
    /// the standing kernel said.
    #[test]
    fn the_authority_says_what_the_standing_said() {
        for mode in [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open] {
            for reach in DECLARED {
                for word in [Standing::Held, Standing::Ask, Standing::Off] {
                    let standings = Standings {
                        change: word,
                        network: word,
                        folders: word,
                        outside: word,
                        deliver: word,
                        publish: word,
                        commit: word,
                        web: word,
                        ..Standings::default()
                    };
                    let mut engine = Engine::new().0.with_standings(standings);
                    engine.mode = Some(mode);
                    let was = approval::standing(mode, reach.class(), Some(word));
                    assert_eq!(engine.stands(reach), was, "{mode:?} {reach:?} {word:?}");
                    // Reading the tree is held whatever a file says.
                    assert_eq!(engine.stands(Reach::Observe), Standing::Held);
                }
            }
        }
    }
}

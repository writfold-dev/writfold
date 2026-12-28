//! The one question at the first start in a project (#1062): asked of the
//! session's tool roots, and its answer given back to them. Only a terminal
//! session has it; with `--prompt` or a script nobody is asked.
mod groups;

use super::Live;
use crate::{
    present::Present,
    roots::{First, Machine, is_browsers, is_registry, named_library, shown},
    wake::{Bell, channel},
};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, TryRecvError},
};
use writfold_harness::event::Mode;
use writfold_harness_view::{
    clock::Cause,
    offer_box::{Choice, Offer},
    scene::Scene,
};

const ALSO: &str =
    "cargo finds its downloaded packages. Your cargo tokens and settings stay hidden.";
const BROWSERS: &str = "Commands are told where the browsers are.";

/// The look for what to ask, and what the box open now asks.
pub(super) struct FirstStart {
    /// The answer of the thread that looks; none once it was taken.
    looking: Option<Receiver<Option<First>>>,
    /// Found, and waiting for the prompt's place to be free.
    found: Option<First>,
    asked: Option<First>,
}

impl FirstStart {
    /// Look on a thread: it walks folders, and the first frame and the keys
    /// do not wait for it.
    pub fn look(live: &Live, wake: &Bell) -> Self {
        let (send, looking) = channel(wake);
        let roots = live.facts.roots.clone();
        writfold_runtime::threads::spawn(move || {
            let found = roots.first(&Machine::here());
            // A session that has been left takes no answer.
            if send.send(found).is_err() {}
        });
        FirstStart {
            looking: Some(looking),
            found: None,
            asked: None,
        }
    }

    /// Open the box once there is something to ask and nothing else holds
    /// the prompt's place: not over a request, a draft or another box.
    pub fn poll(&mut self, present: &mut Present, scene: &Scene, live: &Live) {
        if let Some(looking) = &self.looking {
            match looking.try_recv() {
                Ok(found) => (self.found, self.looking) = (found, None),
                Err(TryRecvError::Disconnected) => self.looking = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        // A folder a command asked for while the box stood or waited is not
        // asked about again: the box is drawn anew, or not at all.
        let held = self.asked.as_ref().or(self.found.as_ref());
        if let Some(held) = held {
            let now = live.facts.roots.still(held.clone());
            if now.as_ref() != Some(held) {
                if self.asked.take().is_some() {
                    present.close_offer();
                    present.clock.mark(Cause::Input);
                }
                self.found = now;
            }
        }
        // In open a command runs with no sandbox and sees them all (#1350):
        // nothing is asked until the mode is another.
        let asks = scene.mode.is_some_and(|shown| shown.mode != Mode::Open);
        if self.found.is_none() || !asks || !present.free_for_offer(scene) {
            return;
        }
        if let Some(first) = self.found.take() {
            let home = std::env::var_os("HOME").map(PathBuf::from);
            present.show_offer(box_of(&first, &home.unwrap_or_default()));
            present.clock.mark(Cause::Input);
            self.asked = Some(first);
        }
    }

    pub fn answer(
        &mut self,
        choice: Choice,
        (present, scene): (&mut Present, &mut Scene),
        live: &Live,
    ) {
        present.close_offer();
        let Some(asked) = self.asked.take() else {
            return;
        };
        // `Later` adds nothing and keeps nothing: the next start asks.
        if choice != Choice::Later {
            let said = live.facts.roots.answer_first(&asked, choice == Choice::Yes);
            scene.note(&writfold_harness_view::decide::escape(&said));
        }
        present.clock.mark(Cause::Input);
    }
}

/// What a yes does beside showing the folders.
fn also(folders: &[PathBuf]) -> Option<String> {
    let cargo = folders.iter().any(|f| is_registry(f)).then_some(ALSO);
    let browsers = folders.iter().any(|f| is_browsers(f)).then_some(BROWSERS);
    let all: Vec<&str> = cargo.into_iter().chain(browsers).collect();
    (!all.is_empty()).then(|| all.join(" "))
}

/// The box's rows: programs of one folder share a line.
pub(super) fn box_of(first: &First, home: &Path) -> Offer {
    let mut programs: Vec<(Vec<&str>, &PathBuf)> = Vec::new();
    for (name, folder) in &first.programs {
        match programs.iter_mut().find(|(_, of)| *of == folder) {
            Some((names, _)) => names.push(name),
            None => programs.push((vec![name], folder)),
        }
    }
    let left_out = first.left_out.iter().map(|folder| {
        let bin = folder.with_file_name("bin");
        let says = if bin.is_dir() {
            format!("Programs in {} may not start.", shown(&bin, home))
        } else {
            "Programs that need it may not start.".to_owned()
        };
        let folder = shown(folder, home);
        format!("{folder}, which may hold a sign-in. {says}")
    });
    let refused = (first.refused.iter())
        .map(|(file, why)| format!("{}: not shown, {why}.", shown(file, home)));
    Offer {
        programs: (programs.into_iter())
            .map(|(names, folder)| (names.join(", "), shown(folder, home)))
            .collect(),
        folders: groups::of(&first.folders, home),
        yes: groups::answer(&first.folders),
        already: first.already,
        also: also(&first.folders),
        left_out: left_out.chain(refused).collect(),
        libraries: (first.folders.iter()).any(|f| named_library(f) && f.is_file()),
        ..Offer::default()
    }
}

#[cfg(test)]
mod tests;

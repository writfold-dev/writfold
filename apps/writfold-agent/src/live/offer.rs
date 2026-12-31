//! The first-start questions (#1062 tools, #1063 KB home): tools first, then
//! KB home, never both in one box. Only a terminal session has them; with
//! `--prompt`, `--once` or a script nobody is asked.
mod groups;

use super::Live;
use crate::{
    present::Present,
    roots::{First, Machine, is_browsers, is_registry, named_library, shown},
    session::Where,
    start::home_offer::{self, Candidate as HomeCandidate},
    wake::{Bell, channel},
};
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, TryRecvError},
};
use writfold_harness::event::Mode;
use writfold_harness_view::{
    clock::Cause,
    offer_box::{Choice, HomeOffer, Offer},
    scene::Scene,
};

const ALSO: &str =
    "cargo finds its downloaded packages. Your cargo tokens and settings stay hidden.";
const BROWSERS: &str = "Commands are told where the browsers are.";

enum AskedBox {
    Tools(First),
    Home(HomeCandidate),
}

/// The look for what to ask, and what the box open now asks.
pub(super) struct FirstStart {
    /// The answer of the thread that looks; none once it was taken.
    looking: Option<Receiver<(Option<First>, Option<HomeCandidate>)>>,
    /// Found tools offer, waiting for the prompt's place to be free.
    found: Option<First>,
    /// Found KB-home candidate (#1063), waiting until tools offer is done.
    home: Option<HomeCandidate>,
    /// Command to record the KB home for `/status` when unrecorded (#1063).
    home_cmd: Option<String>,
    asked: Option<AskedBox>,
}

impl FirstStart {
    /// Look on a thread: it walks folders and checks KB home, so the first
    /// frame and the keys do not wait for it.
    pub fn look(live: &Live, at: &Where, wake: &Bell) -> Self {
        let (send, looking) = channel(wake);
        let roots = live.facts.roots.clone();
        let (kb, cwd) = (at.kb.clone(), at.cwd.clone());
        crate::runtime::spawn_blocking(move || {
            let tools = roots.first(&Machine::here());
            let op_dir = crate::roots::operator_dir_here();
            let home = home_offer::find(&kb, &cwd, op_dir.as_deref());
            // A session that has been left takes no answer.
            if send.send((tools, home)).is_err() {}
        });
        FirstStart {
            looking: Some(looking),
            found: None,
            home: None,
            home_cmd: None,
            asked: None,
        }
    }

    /// Command for `/status` when this repo has no KB home yet (#1063).
    pub fn home_command(&self) -> Option<String> {
        self.home_cmd.clone()
    }

    /// Open the tools box first, then the KB home box once nothing else holds
    /// the prompt's place: not over a request, a draft or another box.
    pub fn poll(&mut self, present: &mut Present, scene: &Scene, live: &Live) {
        if let Some(looking) = &self.looking {
            match looking.try_recv() {
                Ok((tools, home)) => {
                    self.found = tools;
                    if let Some(cand) = home {
                        self.home_cmd = Some(cand.command.clone());
                        if !cand.declined {
                            self.home = Some(cand);
                        }
                    }
                    self.looking = None;
                }
                Err(TryRecvError::Disconnected) => self.looking = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        // A folder a command asked for while the box stood or waited is not
        // asked about again: the box is drawn anew, or not at all.
        let held_tools = match &self.asked {
            Some(AskedBox::Tools(t)) => Some(t),
            _ => self.found.as_ref(),
        };
        if let Some(held) = held_tools {
            let now = live.facts.roots.still(held.clone());
            if now.as_ref() != Some(held) {
                if matches!(self.asked, Some(AskedBox::Tools(_))) {
                    self.asked = None;
                    present.close_offer();
                    present.clock.mark(Cause::Input);
                }
                self.found = now;
            }
        }
        if self.asked.is_some() || !present.free_for_offer(scene) {
            return;
        }
        // 1. Tools box first (#1062); in open mode commands run outside the sandbox.
        let asks_tools = scene.mode.is_some_and(|shown| shown.mode != Mode::Open);
        if asks_tools && let Some(first) = self.found.take() {
            let home = std::env::var_os("HOME").map(PathBuf::from);
            present.show_offer(box_of(&first, &home.unwrap_or_default()));
            present.clock.mark(Cause::Input);
            self.asked = Some(AskedBox::Tools(first));
            return;
        }
        // 2. KB home box second (#1063), never in the same box as tools.
        if (self.found.is_none() || !asks_tools)
            && let Some(cand) = self.home.take()
        {
            present.show_home_offer(HomeOffer {
                project: cand.project.clone(),
                path: cand.path.clone(),
                record_json: cand.record_json.clone(),
                ..HomeOffer::default()
            });
            present.clock.mark(Cause::Input);
            self.asked = Some(AskedBox::Home(cand));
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
        match asked {
            AskedBox::Tools(tools) => {
                // `Later` adds nothing and keeps nothing: the next start asks.
                if choice != Choice::Later {
                    let said = live.facts.roots.answer_first(&tools, choice == Choice::Yes);
                    scene.note(&writfold_harness_view::decide::escape(&said));
                }
            }
            AskedBox::Home(cand) => match choice {
                Choice::Yes => match home_offer::record(&cand) {
                    Ok(said) => {
                        self.home_cmd = None;
                        scene.note(&writfold_harness_view::decide::escape(&said));
                    }
                    Err(why) => {
                        scene.note(&writfold_harness_view::decide::escape(&why));
                    }
                },
                Choice::No => {
                    let op_dir = crate::roots::operator_dir_here();
                    let _ = home_offer::decline(op_dir.as_deref(), &cand.kb, &cand.repo_root);
                    scene.note("nothing written to the KB; /status shows the command for later");
                }
                Choice::Later => {}
            },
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

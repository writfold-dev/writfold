//! The one question at the first start in a project (#1062): asked of the
//! session's tool roots, and its answer given back to them. Only a terminal
//! session has it; with `--prompt` or a script nobody is asked.
use super::Live;
use crate::{
    present::Present,
    roots::{First, Machine, is_registry, shown},
};
use std::path::{Path, PathBuf};
use writfold_harness_view::{
    clock::Cause,
    offer_box::{Choice, Offer},
    scene::Scene,
};

const ALSO: &str =
    "cargo finds its downloaded packages. Your cargo tokens and settings stay hidden.";

/// What the box open now asks.
pub(super) struct FirstStart {
    asked: Option<First>,
}

impl FirstStart {
    /// Open the box, when there is something to ask.
    pub fn open(live: &Live, present: &mut Present) -> Self {
        let asked = live.facts.roots.first(&Machine::here());
        if let Some(first) = &asked {
            let home = std::env::var_os("HOME").map(PathBuf::from);
            present.show_offer(box_of(first, &home.unwrap_or_default()));
        }
        FirstStart { asked }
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
        let who = match bin.is_dir() {
            true => format!("Programs in {}", shown(&bin, home)),
            false => "Programs that need it".to_owned(),
        };
        let folder = shown(folder, home);
        format!("{folder}, which may hold a sign-in. {who} may not start.")
    });
    Offer {
        programs: (programs.into_iter())
            .map(|(names, folder)| (names.join(", "), shown(folder, home)))
            .collect(),
        folders: first.folders.iter().map(|f| shown(f, home)).collect(),
        already: first.already,
        also: (first.folders.iter().any(|f| is_registry(f))).then(|| ALSO.to_owned()),
        left_out: left_out.collect(),
        ..Offer::default()
    }
}

#[cfg(test)]
mod tests;

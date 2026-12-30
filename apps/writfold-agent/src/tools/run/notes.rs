//! Post-command diagnostic notes appended beneath a `run` call's output.
use super::{Run, barred, own, repos, shell};
use std::path::{Path, PathBuf};
use writfold_harness::tool::Call;

impl Run {
    /// The notes that go under what the command printed.
    pub(super) fn under(
        &self,
        call: &Call,
        (open, failed): (bool, bool),
        (words, roots): (Option<&[String]>, &crate::roots::Roots),
        (tree, written, kept): (&Path, &[PathBuf], (&[PathBuf], bool)),
        text: &mut String,
    ) {
        if !open {
            if failed {
                self.failure_notes(call, (words, roots), text);
            }
            own::notes(failed, (tree, written), text);
            repos::note(failed, tree, kept, text);
            self.other_note(words, tree, text);
        }
        self.roots_note(open, text);
        self.lost_note(text);
    }

    /// What to add under a contained command that failed: why the sandbox
    /// or the shell may be the reason.
    fn failure_notes(
        &self,
        call: &Call,
        (words, roots): (Option<&[String]>, &crate::roots::Roots),
        text: &mut String,
    ) {
        // Only a line that is no plain argv is read by a shell.
        if words.is_none() {
            let notes = shell::notes(&call.subject, text);
            text.push_str(&notes);
        }
        text.push_str(barred::browser(text));
        text.push_str(&barred::no_sign_in(words, roots));
        text.push_str(crate::roots::only_the_registry(roots, text).unwrap_or_default());
        if let Some(unloaded) = barred::unloaded(text) {
            let note = barred::library(call.id, unloaded, &self.roots);
            text.push_str(&note);
        }
    }

    /// A name a command starts that is not the file the operator's shell
    /// starts (#1112): the program it named, and those a project's files
    /// call for, which its own programs start by name.
    fn other_note(&self, words: Option<&[String]>, tree: &Path, text: &mut String) {
        let mut names = crate::roots::wanted(tree);
        let named = words.and_then(<[String]>::first);
        names.extend(named.map(String::as_str).filter(|name| !name.contains('/')));
        names.sort_unstable();
        names.dedup();
        for (name, theirs, got) in self.roots.now().others(&names) {
            // For a name the model gave, no path of the operator's is said.
            let is = if named.is_some_and(|named| named == name) {
                format!("another program of the name `{name}` stands on your PATH")
            } else {
                let (got, theirs) = (got.display(), theirs.display());
                format!(
                    "in a command `{name}` is {got}, not {theirs} as in your shell, which commands are not shown"
                )
            };
            text.push_str(&format!(
                "\nnote: {is}\nnext: tell the operator; the next start asks to show it\n"
            ));
        }
    }

    /// What the tool roots did or did not do, when it matters. A command
    /// with no sandbox sees what a root would have shown, so roots nobody
    /// accepted are nothing to it (#1350).
    pub(super) fn roots_note(&self, free: bool, text: &mut String) {
        let roots = self.roots.now();
        if let Some(why) = &roots.problem {
            text.push_str(&format!("\ntool roots: none bound: {why}\n"));
        } else if roots.waiting.is_some() && !free {
            text.push_str("\ntool roots: the project declares some and the operator has not accepted them, so nothing is bound\nnext: the operator runs `writfold --kb DIR --run RUN --accept-tool-roots`\n");
        }
        for (library, why) in roots.unshown_libraries().iter().filter(|_| !free) {
            let library = library.display();
            text.push_str(&format!(
                "\ntool roots: {library} is not shown: {why}\nnext: tell the operator; the next start asks about what is loaded then\n"
            ));
        }
    }
}

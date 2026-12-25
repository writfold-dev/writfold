//! What a contained command is told of Writfold's own folder (#1450), which
//! it finds empty and in place.
use std::path::PathBuf;
use writfold_runtime::contain::own::{here, pinned};

const EMPTY: &str = "note: Writfold's own folder is empty in the sandbox; the `read` tool still shows harness.toml after its question";

/// What `mv` and `rm` print of a folder that is held where it is.
const HELD: [&str; 2] = ["Device or resource busy", "Invalid cross-device link"];

/// Add to `text`, what the command printed, the lines it calls for.
pub(super) fn notes(failed: bool, written: &[PathBuf], text: &mut String) {
    noted(&here(), failed, written, text);
}

/// [`notes`] for `own`, Writfold's folders.
fn noted(own: &[PathBuf], failed: bool, written: &[PathBuf], text: &mut String) {
    // Nothing is said of a command that worked.
    if !failed {
        return;
    }
    // A path in the folder is named under `.config`, or under the XDG one.
    let empty = text.contains(".config/writfold")
        || own.iter().any(|at| text.contains(&*at.to_string_lossy()));
    let held = HELD.iter().any(|words| text.contains(words));
    if empty {
        text.push_str(&format!("\n{EMPTY}\n"));
    }
    let folders = if held {
        pinned(own, written)
    } else {
        Vec::new()
    };
    if !folders.is_empty() {
        let folders: Vec<String> = folders.iter().map(|at| at.display().to_string()).collect();
        text.push_str(&format!(
            "\nnote: {} holds Writfold's own folder and stays in place: copy and remove instead\n",
            folders.join(" and ")
        ));
    }
}

#[cfg(test)]
mod tests;

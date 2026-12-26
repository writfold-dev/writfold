//! The lines that say what a child's tree did not record.
use crate::quoted::quoted;
use std::path::Path;

fn named(paths: &[String]) -> String {
    let named: Vec<String> = paths.iter().map(|path| quoted(path)).collect();
    named.join(", ")
}

/// What is said as a tree is made.
pub(super) fn not_in_the_snapshot(left_out: &[String]) -> Option<String> {
    (!left_out.is_empty()).then(|| {
        format!(
            "left out of this agent's tree, as your tree holds them: {}",
            named(left_out)
        )
    })
}

/// The report's `line` of a sealed tree at `path`, with what the snapshot
/// left out and what the tree holds that its commit does not.
pub(super) fn sealed(line: String, snapshot: &[String], still: &[String], path: &Path) -> String {
    let mut out = line;
    if !snapshot.is_empty() {
        out.push_str(&format!(
            "\n# left out when the tree was made: {}",
            named(snapshot)
        ));
    }
    if !still.is_empty() {
        let at = quoted(&path.display().to_string());
        out.push_str(&format!(
            "\n# left out of the commit: {}; the tree is kept, they are in {at}",
            named(still)
        ));
    }
    out
}

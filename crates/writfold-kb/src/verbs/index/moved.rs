//! What a comparison says when the KB or the index moved under it.
use crate::emit::Answer;

/// Say that a comparison claims nothing, if it moved.
pub(super) fn moved(moved: bool, answer: &mut Answer) -> bool {
    if moved {
        answer.partial = true;
        answer.notes.push(
            "the KB or the index moved while it was compared: nothing was replaced and nothing is claimed about the index; run it again".into(),
        );
    }
    moved
}

/// A row that does not match a rebuild of a tree that moved says `moved`,
/// not `differs`: nothing is known to be wrong. The checks of the index
/// alone, `fts-integrity`, `sqlite-integrity` and `substring-probes`,
/// keep their word.
pub(super) fn unsettled(answer: &mut Answer) {
    for row in &mut answer.rows {
        let compared = row.kind == "table" || row.id == "trigram-index";
        if compared && row.status.as_deref() == Some("differs") {
            row.status = Some("moved".into());
        }
    }
}

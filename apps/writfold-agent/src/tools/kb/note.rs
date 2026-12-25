//! What a `checkpoint` call's block shows of what was written (#985).

/// The row a checkpoint's block shows of what was written: its note,
/// without the place it was written to.
pub(super) fn written(line: &str, text: &str) -> Option<String> {
    let note = line.split_whitespace().next() == Some("checkpoint");
    let row = (text.lines()).find(|row| note && row.trim_start().starts_with("note: "))?;
    let row = row.rsplit_once(" @").map_or(row, |(said, _)| said);
    Some(format!("{}\n", row.trim_start()))
}

#[cfg(test)]
mod tests {
    use super::written;

    #[test]
    fn the_note_of_a_checkpoint_is_shown_and_nothing_else_is() {
        let text = "run r [open]\ncheckpoint entry 1 of 1 @runs/r/checkpoint.md:2\n  note: parser done @runs/r/checkpoint.md:4\n# note: commit it\n";
        assert_eq!(
            written("checkpoint --run r", text).as_deref(),
            Some("note: parser done\n")
        );
        assert_eq!(written("find note", text), None);
        assert_eq!(written("checkpoint --run r", "run r [open]\n"), None);
    }
}

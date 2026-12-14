use super::{RESIZE, block, wrap};

#[test]
fn long_commands_break_at_spaces_with_a_continuation() {
    let line = "writfold kb gate cover review-list tests supported REF… --by WHO".to_owned();
    let rows = wrap(std::slice::from_ref(&line), 30);
    assert!(rows.len() > 1, "{rows:?}");
    for row in &rows[..rows.len() - 1] {
        assert!(row.ends_with(" \\") && row.chars().count() <= 30, "{row}");
    }
    let joined: String = rows
        .iter()
        .map(|r| r.trim_end_matches(" \\").trim_start().to_owned())
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(joined, line);
    let comment = wrap(&["# step a/b/c/d/e/f/g/h/i/j/k/l/m".into()], 12);
    assert!(
        comment.iter().all(|r| r.starts_with('#') && r.len() <= 12),
        "{comment:?}"
    );
}

#[test]
fn command_too_tall_for_the_overlay_is_replaced_as_a_whole() {
    let command = "writfold kb gate cover review-list tests supported REF --by WHO --run A";
    assert_eq!(block(command, 59, 1), [RESIZE]);
    assert_eq!(block(command, 59, 2).len(), 2);
}

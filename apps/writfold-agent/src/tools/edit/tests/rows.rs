//! The rows an edit shows the operator.
use super::super::numbered;

/// The operator sees the change: rows that are the same at the start and
/// the end of both are left out, and each row keeps its own line number.
#[test]
fn an_edits_rows_are_only_what_changed() {
    let rows = numbered("a\nb\nc", "a\nB\nc", 41);
    assert_eq!(rows, ["42 - b", "42 + B"]);
    assert_eq!(numbered("a\nz", "a\nn\nz", 1), ["2 + n"]);
    assert_eq!(numbered("a\na", "a", 1), ["2 - a"]);
    assert_eq!(numbered("", "x", 7), ["7 + x"]);
    assert!(numbered("a", "a", 1).is_empty());
}

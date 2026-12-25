use super::*;

/// The RFC's table of pastes.
#[test]
fn the_pastes_of_the_table_fold_or_stay() {
    for (what, lines, characters, fold) in [
        ("a URL", 1, 300, false),
        ("a signed URL", 1, 900, true),
        ("a command", 3, 299, false),
        ("an error message", 2, 200, false),
        ("a compiler error", 12, 700, true),
        ("a stack trace", 20, 1_500, true),
        ("a table of 3 rows", 3, 100, false),
        ("a table of 10 rows", 10, 300, true),
        ("a paragraph", 1, 480, false),
        ("a longer paragraph", 1, 481, true),
        ("one line of JSON", 1, 50_000, true),
    ] {
        assert_eq!(folds(lines, characters), fold, "{what}");
    }
}

#[test]
fn more_of_either_never_unfolds() {
    for lines in 0..=20 {
        for characters in 0..=1_000 {
            assert_eq!(folds(lines, characters), lines > 6 || characters > 480);
        }
    }
}

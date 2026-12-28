//! Whether a reader of an index that is behind the KB reads it through
//! a view, or does as it did before (#1285).
//!
//! One function with no input but its arguments, so that the choice has
//! one place and its test is a table. It moves to `writfold-core` with
//! its theorems in #1284; the two inputs for a reader of `edges` come
//! with the first such reader.

/// What a reader does with a stored index that is behind the KB.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Admit {
    /// It reads the index through a view at its own observation.
    Use,
    /// It does as it did before: it brings the index up to date, or
    /// takes one that another process brought up to date.
    Refresh,
}

/// [`Admit::Use`] only when every fact the reader requires was tested
/// through the view (`listed`), and the files that differ from the
/// stored index are `bytes` long together and no more than `bound`.
pub fn admit(listed: bool, bytes: u64, bound: u64) -> Admit {
    if listed && bytes <= bound {
        Admit::Use
    } else {
        Admit::Refresh
    }
}

#[cfg(test)]
mod tests {
    use super::{Admit, admit};

    /// Every row: an unlisted reader never uses the view, and a listed
    /// one does up to the bound and at it, and not one byte past it.
    #[test]
    fn the_choice_is_a_table() {
        const BOUND: u64 = 8 * 1024 * 1024;
        let table = [
            (true, 0, Admit::Use),
            (true, 1, Admit::Use),
            (true, BOUND - 1, Admit::Use),
            (true, BOUND, Admit::Use),
            (true, BOUND + 1, Admit::Refresh),
            (true, u64::MAX, Admit::Refresh),
            (false, 0, Admit::Refresh),
            (false, 1, Admit::Refresh),
            (false, BOUND, Admit::Refresh),
            (false, BOUND + 1, Admit::Refresh),
            (false, u64::MAX, Admit::Refresh),
        ];
        for (listed, bytes, choice) in table {
            assert_eq!(admit(listed, bytes, BOUND), choice, "{listed} {bytes}");
        }
        // A bound of nothing: only a reader with nothing to derive.
        assert_eq!(admit(true, 0, 0), Admit::Use);
        assert_eq!(admit(true, 1, 0), Admit::Refresh);
    }
}

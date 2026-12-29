//! Pure focus and Enter rules for lists under `/` and `@` (#1687, W4 pure
//! kernel subset; `docs/rfcs/2026-12-26-one-machinery-for-words-that-act.md`).
//!
//! One rule for both sources matched on the input thread (`rows.word == word`
//! and `rows.finished == true`) and sources arriving from the names thread.

/// The identity of a word as it stands: its opener offset, letters, and edit
/// revision so a letter typed or removed always makes another word.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WordKey<'a> {
    pub at: usize,
    pub letters: &'a str,
    pub rev: u64,
}

/// The candidate rows currently held for a word, and whether the source has
/// finished looking.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rows<'a> {
    pub word: WordKey<'a>,
    pub ids: &'a [&'a str],
    pub finished: bool,
}

/// What Enter on an open list does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Enter<'a> {
    /// Take the row with this identity.
    Take(&'a str),
    /// The word already names the target row, or no list is open (finished
    /// with no rows): send the draft.
    Send,
    /// Rows for the word as it stands have not arrived yet (or typed ahead
    /// before an unfinished source has finished): wait.
    Wait,
    /// The last frame for this word showed no focus or its shown row is gone:
    /// take nothing and send nothing.
    Nothing,
}

fn contains(ids: &[&str], target: &str) -> bool {
    let mut index = 0;
    while let Some(&id) = ids.get(index) {
        if id == target {
            return true;
        }
        index = index.saturating_add(1);
    }
    false
}

/// The row a frame shows in focus for `word`:
/// 1. The row a key moved to for this word, while it is among `rows`.
/// 2. Else the row the last frame for this word showed, while it is among `rows`.
/// 3. Else, if a frame for this word showed a row that is now gone, `None`
///    (another row takes focus by a key, not by itself).
/// 4. Else the first row of `rows` (when `rows` answer `word`).
pub fn focus<'a>(
    word: WordKey<'a>,
    moved: Option<(WordKey<'a>, &'a str)>,
    last: Option<(WordKey<'a>, &'a str)>,
    rows: Rows<'a>,
) -> Option<&'a str> {
    if rows.word != word || rows.ids.is_empty() {
        return None;
    }
    if let Some((of, id)) = moved
        && of == word
        && contains(rows.ids, id)
    {
        return Some(id);
    }
    if let Some((of, id)) = last
        && of == word
    {
        return contains(rows.ids, id).then_some(id);
    }
    rows.ids.first().copied()
}

/// What Enter does for `word`:
/// - `named`: the row ID the word already names (when it acts), if any.
/// - `moved`: the row a key moved to for a word.
/// - `painted`: whether the last frame was drawn for a word, and which row
///   (if any) that frame showed in focus.
/// - `rows`: the current rows and whether the source has finished.
pub fn enter<'a>(
    word: WordKey<'a>,
    named: Option<&'a str>,
    moved: Option<(WordKey<'a>, &'a str)>,
    painted: Option<(WordKey<'a>, Option<&'a str>)>,
    rows: Rows<'a>,
) -> Enter<'a> {
    // Rule 1: no rows for the word as it stands -> wait.
    if rows.word != word {
        return Enter::Wait;
    }
    // Rule 6: empty rows -> send if finished, wait otherwise.
    if rows.ids.is_empty() {
        return if rows.finished {
            Enter::Send
        } else {
            Enter::Wait
        };
    }
    let pick_or_send = |id: &'a str| {
        if named == Some(id) {
            Enter::Send
        } else {
            Enter::Take(id)
        }
    };
    // Rule 2: row moved to by a key, while among rows.
    if let Some((of, id)) = moved
        && of == word
        && contains(rows.ids, id)
    {
        return pick_or_send(id);
    }
    // Rule 3: last frame drawn for this word.
    if let Some((of, shown)) = painted
        && of == word
    {
        return match shown {
            Some(id) if contains(rows.ids, id) => pick_or_send(id),
            _ => Enter::Nothing,
        };
    }
    // Rule 4: typed ahead of the screen.
    if !rows.finished {
        return Enter::Wait;
    }
    match rows.ids.first().copied() {
        Some(id) => pick_or_send(id),
        None => Enter::Send,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wk(letters: &str, rev: u64) -> WordKey<'_> {
        WordKey {
            at: 0,
            letters,
            rev,
        }
    }

    #[test]
    fn focus_laws_hold_across_moves_frames_and_late_rows() {
        let w = wk("a", 1);
        let other = wk("ab", 2);
        let r1 = Rows {
            word: w,
            ids: &["a.rs", "ab.rs"],
            finished: false,
        };
        // Starts at first row.
        assert_eq!(focus(w, None, None, r1), Some("a.rs"));
        // Better row arrives above after frame showed "a.rs": focus stays held.
        let r2 = Rows {
            word: w,
            ids: &["a", "a.rs", "ab.rs"],
            finished: true,
        };
        assert_eq!(focus(w, None, Some((w, "a.rs")), r2), Some("a.rs"));
        // Key move wins over last frame.
        assert_eq!(
            focus(w, Some((w, "ab.rs")), Some((w, "a.rs")), r2),
            Some("ab.rs")
        );
        // Word changed: old move and old frame are forgotten, focus starts at first.
        let r_other = Rows {
            word: other,
            ids: &["ab.rs", "abc.rs"],
            finished: true,
        };
        assert_eq!(
            focus(other, Some((w, "a.rs")), Some((w, "a.rs")), r_other),
            Some("ab.rs")
        );
        // Rows for another word yield None.
        assert_eq!(focus(other, None, None, r2), None);
        // Frame showed a row that is now gone: None until a key moves.
        let r_gone = Rows {
            word: w,
            ids: &["b.rs"],
            finished: true,
        };
        assert_eq!(focus(w, None, Some((w, "a.rs")), r_gone), None);
    }

    #[test]
    fn enter_laws_hold_across_all_six_rules() {
        let w = wk("re", 1);
        let old = wk("r", 0);
        let rows = Rows {
            word: w,
            ids: &["review", "readme"],
            finished: true,
        };
        // Rule 1: stale rows for an earlier word -> Wait (half-typed never sent).
        let stale = Rows {
            word: old,
            ids: &[],
            finished: true,
        };
        assert_eq!(enter(w, None, None, None, stale), Enter::Wait);
        // Rule 2: moved row wins over painted row; late rows change nothing.
        assert_eq!(
            enter(
                w,
                None,
                Some((w, "readme")),
                Some((w, Some("review"))),
                rows
            ),
            Enter::Take("readme")
        );
        // Rule 3: painted focus taken even when a better row arrived above it.
        let late = Rows {
            word: w,
            ids: &["re", "review", "readme"],
            finished: true,
        };
        assert_eq!(
            enter(w, None, None, Some((w, Some("review"))), late),
            Enter::Take("review")
        );
        // Rule 3b: painted showed none or its row disappeared -> Nothing.
        assert_eq!(enter(w, None, None, Some((w, None)), rows), Enter::Nothing);
        assert_eq!(
            enter(w, None, None, Some((w, Some("gone"))), rows),
            Enter::Nothing
        );
        // Rule 4: typed ahead of screen -> first row if finished, Wait if unfinished.
        let unfinished = Rows {
            word: w,
            ids: &["review"],
            finished: false,
        };
        assert_eq!(enter(w, None, None, None, unfinished), Enter::Wait);
        assert_eq!(enter(w, None, None, None, rows), Enter::Take("review"));
        // Rule 5: word already names the target row -> Send; names another -> Take target.
        assert_eq!(
            enter(w, Some("review"), None, Some((w, Some("review"))), rows),
            Enter::Send
        );
        assert_eq!(
            enter(w, Some("review"), Some((w, "readme")), None, rows),
            Enter::Take("readme")
        );
        // Rule 6: empty rows -> Send when finished, Wait when unfinished.
        let empty_done = Rows {
            word: w,
            ids: &[],
            finished: true,
        };
        let empty_busy = Rows {
            word: w,
            ids: &[],
            finished: false,
        };
        assert_eq!(enter(w, None, None, None, empty_done), Enter::Send);
        assert_eq!(enter(w, None, None, None, empty_busy), Enter::Wait);
    }
}

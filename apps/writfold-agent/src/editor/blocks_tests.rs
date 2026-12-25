//! Folded pastes under the keys (#1464). P4: after any keys the blocks are
//! in order, apart and in the text, and the cursor is never inside a folded
//! one. P11: a word counts the text it stands for.
use super::*;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

const LOG: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\n";

fn press(draft: &mut Draft, code: KeyCode, modifiers: KeyModifiers) {
    draft.key(KeyEvent::new(code, modifiers));
}

fn plain(draft: &mut Draft, code: KeyCode) {
    press(draft, code, KeyModifiers::NONE);
}

fn ctrl(draft: &mut Draft, letter: char) {
    press(draft, KeyCode::Char(letter), KeyModifiers::CONTROL);
}

/// The number, place and state of each folded paste.
fn folded(draft: &Draft) -> Vec<(usize, usize, usize, bool)> {
    (draft.pastes().folded.iter())
        .map(|f| (f.block.number, f.block.from, f.block.to, f.on))
        .collect()
}

/// `see ` and a folded log, the cursor after it.
fn with_log() -> Result<Draft, Refused> {
    let mut draft = Draft::default();
    draft.insert("see ")?;
    draft.paste(LOG)?;
    Ok(draft)
}

#[test]
fn a_folded_paste_says_its_lines_and_its_length() -> Result<(), Refused> {
    let pasted = Draft::default().paste(LOG)?;
    assert_eq!(pasted.folded, Some((7, LOG.len())));
    Ok(())
}

#[test]
fn a_short_paste_is_text_and_a_long_one_is_one_word() -> Result<(), Refused> {
    let mut draft = Draft::default();
    assert_eq!(draft.paste("a\nb")?.folded, None);
    assert_eq!(folded(&draft), Vec::new());
    let draft = with_log()?;
    assert_eq!(folded(&draft), [(1, 4, 4 + LOG.len(), false)]);
    assert!(!draft.leads_as_prompt());
    Ok(())
}

#[test]
fn backspace_goes_onto_a_paste_then_removes_it_and_ctrl_y_puts_it_back() -> Result<(), Refused> {
    let mut draft = with_log()?;
    plain(&mut draft, KeyCode::Backspace);
    assert_eq!(draft.cursor, 4);
    assert_eq!(folded(&draft), [(1, 4, 4 + LOG.len(), true)]);
    plain(&mut draft, KeyCode::Backspace);
    assert_eq!(draft.text, "see ");
    assert_eq!(folded(&draft), Vec::new());
    ctrl(&mut draft, 'y');
    assert_eq!(draft.text, format!("see {LOG}"));
    assert_eq!(folded(&draft), [(1, 4, 4 + LOG.len(), false)]);
    // Twice is two pastes, and the second has a number of its own.
    ctrl(&mut draft, 'y');
    let numbers: Vec<usize> = folded(&draft).iter().map(|f| f.0).collect();
    assert_eq!(numbers, [1, 2]);
    Ok(())
}

#[test]
fn the_cursor_steps_onto_a_paste_and_over_it_and_typing_goes_after() -> Result<(), Refused> {
    let mut draft = with_log()?;
    plain(&mut draft, KeyCode::Left);
    assert_eq!((draft.cursor, draft.pastes().at), (4, Some(false)));
    plain(&mut draft, KeyCode::Left);
    // Off it, before it.
    assert_eq!((draft.cursor, draft.pastes().at), (4, None));
    plain(&mut draft, KeyCode::Left);
    assert_eq!((draft.cursor, draft.pastes().at), (3, None));
    plain(&mut draft, KeyCode::Right);
    plain(&mut draft, KeyCode::Right);
    plain(&mut draft, KeyCode::Right);
    assert_eq!((draft.cursor, draft.pastes().at), (4 + LOG.len(), None));
    plain(&mut draft, KeyCode::Left);
    plain(&mut draft, KeyCode::Char('!'));
    assert_eq!(draft.text, format!("see {LOG}!"));
    Ok(())
}

#[test]
fn delete_before_a_paste_goes_onto_it() -> Result<(), Refused> {
    let mut draft = with_log()?;
    ctrl(&mut draft, 'a');
    for _ in 0..4 {
        plain(&mut draft, KeyCode::Right);
    }
    // Before it, then onto it.
    assert_eq!((draft.cursor, draft.pastes().at), (4, None));
    plain(&mut draft, KeyCode::Right);
    assert_eq!((draft.cursor, draft.pastes().at), (4, Some(false)));
    plain(&mut draft, KeyCode::Delete);
    assert_eq!(draft.text, "see ");
    Ok(())
}

#[test]
fn tab_unfolds_and_folds_and_esc_leaves() -> Result<(), Refused> {
    let mut draft = with_log()?;
    assert!(!draft.tab(), "after a paste there is nothing to unfold");
    plain(&mut draft, KeyCode::Backspace);
    assert!(draft.tab());
    assert_eq!((draft.cursor, draft.pastes().at), (4, Some(true)));
    assert_eq!(folded(&draft), Vec::new());
    // Edited while unfolded, and counted again. What is put at its very
    // start is outside it.
    plain(&mut draft, KeyCode::Right);
    plain(&mut draft, KeyCode::Char('x'));
    press(&mut draft, KeyCode::Enter, KeyModifiers::ALT);
    assert!(draft.escape());
    let block = draft.pastes().folded.first().map(|f| f.block);
    let counted = block.map(|b| (b.number, b.lines, b.characters));
    assert_eq!(counted, Some((1, 8, LOG.len() + 2)));
    assert_eq!(draft.cursor, block.map_or(0, |b| b.to));
    assert!(!draft.escape(), "the next esc is the turn's");
    plain(&mut draft, KeyCode::Left);
    assert!(draft.escape());
    assert_eq!(draft.pastes().at, None);
    Ok(())
}

#[test]
fn a_number_is_not_given_again_and_a_leading_paste_is_no_command() -> Result<(), Refused> {
    let mut draft = Draft::default();
    draft.paste(&format!("/quit\n{LOG}"))?;
    assert!(draft.leads_as_prompt());
    plain(&mut draft, KeyCode::Esc);
    draft.paste(LOG)?;
    assert_eq!(folded(&draft).first().map(|f| f.0), Some(2));
    draft.clear();
    draft.paste(LOG)?;
    assert_eq!(folded(&draft).first().map(|f| f.0), Some(3));
    Ok(())
}

#[test]
fn a_mark_that_joins_a_pastes_last_letter_takes_none_of_it() -> Result<(), Refused> {
    let mut draft = with_log()?;
    plain(&mut draft, KeyCode::Char('\u{301}'));
    plain(&mut draft, KeyCode::Backspace);
    assert_eq!(draft.text, format!("see {LOG}"));
    assert_eq!(folded(&draft), [(1, 4, 4 + LOG.len(), false)]);
    press(&mut draft, KeyCode::Char('b'), KeyModifiers::ALT);
    assert_eq!((draft.cursor, draft.pastes().at), (4, Some(false)));
    Ok(())
}

#[test]
fn a_paste_cut_to_one_byte_folds_and_takes_a_letter_after_it() -> Result<(), Refused> {
    for left in [1, 2, 3] {
        let mut draft = with_log()?;
        plain(&mut draft, KeyCode::Backspace);
        assert!(draft.tab());
        for _ in left..LOG.len() {
            plain(&mut draft, KeyCode::Delete);
        }
        assert!(draft.tab(), "{left}");
        ctrl(&mut draft, 'a');
        for _ in 0..6 {
            plain(&mut draft, KeyCode::Right);
        }
        plain(&mut draft, KeyCode::Char('!'));
        assert!(draft.text.ends_with('!'), "{left}: {:?}", draft.text);
        assert_eq!(draft.text.len(), 4 + left + 1, "{left}");
    }
    Ok(())
}

#[test]
fn an_at_word_ends_where_a_folded_paste_begins() -> Result<(), Refused> {
    let mut draft = Draft::default();
    for letter in "see @fo".chars() {
        plain(&mut draft, KeyCode::Char(letter));
    }
    draft.paste(&format!("x{LOG}"))?;
    plain(&mut draft, KeyCode::Left);
    plain(&mut draft, KeyCode::Left);
    let word = draft.word();
    assert_eq!(word.as_ref().map(|word| word.letters.as_str()), Some("fo"));
    // Taking a row leaves the paste whole after the path.
    if let Some(word) = word {
        draft.take(&word, Picked::taken("foo.rs"));
    }
    assert_eq!(draft.text, format!("see @foo.rs x{LOG}"));
    Ok(())
}

#[test]
fn esc_at_the_very_end_of_an_unfolded_paste_is_the_turns() -> Result<(), Refused> {
    let mut draft = with_log()?;
    plain(&mut draft, KeyCode::Backspace);
    assert!(draft.tab());
    ctrl(&mut draft, 'e');
    for _ in 0..7 {
        plain(&mut draft, KeyCode::Down);
    }
    assert_eq!(draft.cursor, 4 + LOG.len());
    assert!(!draft.escape());
    Ok(())
}

/// Put back after it was sent, a paste is a new one (#1511).
#[test]
fn a_paste_put_back_after_it_was_sent_has_a_new_number() -> Result<(), Refused> {
    let mut draft = with_log()?;
    plain(&mut draft, KeyCode::Backspace);
    plain(&mut draft, KeyCode::Backspace);
    ctrl(&mut draft, 'y');
    assert_eq!(folded(&draft).first().map(|f| f.0), Some(1));
    draft.clear();
    ctrl(&mut draft, 'y');
    assert_eq!(folded(&draft).first().map(|f| f.0), Some(2));
    // Cut and never sent, it is still itself.
    let mut draft = with_log()?;
    plain(&mut draft, KeyCode::Backspace);
    plain(&mut draft, KeyCode::Backspace);
    draft.clear();
    ctrl(&mut draft, 'y');
    assert_eq!(folded(&draft).first().map(|f| f.0), Some(1));
    Ok(())
}

/// A folded paste takes the cells of its word, ` paste 1 · 8 lines `, not
/// those of its text: up and down keep the column the screen shows (#1511).
#[test]
fn up_and_down_count_a_folded_paste_as_its_word() -> Result<(), Refused> {
    let word = " paste 1 . 7 lines ".len();
    let mut draft = Draft::default();
    draft.paste("a\nb\nc\nd\ne\nf\ng")?;
    for letter in "xyz\n0123456789012345678901234".chars() {
        match letter {
            '\n' => press(&mut draft, KeyCode::Enter, KeyModifiers::ALT),
            _ => plain(&mut draft, KeyCode::Char(letter)),
        }
    }
    let (first, second) = draft
        .text
        .rsplit_once('\n')
        .map_or((0, 0), |(a, b)| (a.len(), b.len()));
    // From the end of the second row: past the word and `xyz`.
    draft.vertical(false);
    assert_eq!(draft.cursor, first, "{word} {second}");
    // Down again: under the end of `xyz`, the word's cells and three.
    draft.vertical(true);
    assert_eq!(draft.cursor, first + 1 + word + 3);
    // And a column inside the word goes onto the paste.
    for _ in 0..word + 3 - 5 {
        plain(&mut draft, KeyCode::Left);
    }
    draft.vertical(false);
    assert_eq!(draft.cursor, 0);
    assert_eq!(folded(&draft).first().map(|f| f.3), Some(true));
    Ok(())
}

mod any_keys;

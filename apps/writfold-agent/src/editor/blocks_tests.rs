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
    let pasted = draft.paste(LOG)?;
    assert_eq_pasted(pasted);
    Ok(draft)
}

#[track_caller]
fn assert_eq_pasted(pasted: Pasted) {
    debug_assert_eq!(pasted.folded, Some((7, LOG.len())));
}

#[test]
fn a_short_paste_is_text_and_a_long_one_is_one_word() -> Result<(), Refused> {
    let mut draft = Draft::default();
    assert_eq!(draft.paste("a\nb")?.folded, None);
    assert_eq!(folded(&draft), Vec::new());
    let draft = with_log()?;
    assert_eq!(folded(&draft), [(1, 4, 4 + LOG.len(), false)]);
    assert!(!draft.begins_with_paste());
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
    assert!(draft.begins_with_paste());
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

struct Rng(u64);

impl Rng {
    fn below(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        let bound = u64::try_from(bound).unwrap_or(1).max(1);
        usize::try_from((self.0 >> 33) % bound).unwrap_or_default()
    }
}

/// Every property that must hold after any key.
#[track_caller]
fn sound(draft: &Draft, case: usize) {
    let mut after = 0;
    for block in &draft.blocks.list {
        debug_assert!(
            after <= block.from && block.from < block.to,
            "case {case}: order {:?}",
            draft.blocks.list
        );
        after = block.to;
        let text = draft.text.get(block.from..block.to);
        debug_assert!(text.is_some(), "case {case}: {block:?}");
        let mut counted = *block;
        counted.count(text.unwrap_or_default());
        debug_assert_eq!(*block, counted, "case {case}");
        let inside = block.folded && block.from < draft.cursor && draft.cursor < block.to;
        debug_assert!(!inside, "case {case}: inside {block:?}");
    }
    debug_assert!(
        draft.text.is_char_boundary(draft.cursor),
        "case {case}: edge {} {:?}",
        draft.cursor,
        draft.text
    );
    if draft.blocks.on {
        let held = draft.blocks.starting(draft.cursor);
        debug_assert!(held.is_some(), "case {case}: on nothing");
    }
}

/// The text and every block's range.
fn standing(draft: &Draft) -> (String, Vec<(usize, usize)>) {
    let ranges = draft.blocks.list.iter().map(|b| (b.from, b.to));
    (draft.text.clone(), ranges.collect())
}

const PASTES: [&str; 4] = [
    LOG,
    "a b\n\n\n\n\n\n\n",
    "e\u{301}界\n1\n2\n3\n4\n5\n6",
    "word ",
];

#[test]
fn any_keys_keep_the_blocks_sound() -> Result<(), Refused> {
    use KeyCode::{Backspace, Char, Delete, Down, End, Enter, Home, Left, Right, Up};
    let (none, ctl, alt) = (KeyModifiers::NONE, KeyModifiers::CONTROL, KeyModifiers::ALT);
    let keys = [
        (Left, none),
        (Right, none),
        (Up, none),
        (Down, none),
        (Home, none),
        (End, none),
        (Left, ctl),
        (Right, ctl),
        (Backspace, none),
        (Delete, none),
        (Backspace, alt),
        (Char('w'), ctl),
        (Char('u'), ctl),
        (Char('k'), ctl),
        (Char('y'), ctl),
        (Char('d'), alt),
        (Char('x'), none),
        (Char(' '), none),
        (Char('\u{301}'), none),
        (Enter, alt),
    ];
    let mut rng = Rng(1464);
    let mut folds = 0_usize;
    for case in 0..2000 {
        let mut draft = Draft::default();
        for _ in 0..40 {
            let was = standing(&draft);
            let mut presents = false;
            match rng.below(8) {
                0 => {
                    let paste = PASTES.get(rng.below(PASTES.len()));
                    folds += usize::from(draft.paste(paste.unwrap_or(&LOG))?.folded.is_some());
                }
                1 => presents = draft.tab(),
                2 => presents = draft.escape(),
                _ => {
                    let (code, held) = keys
                        .get(rng.below(keys.len()))
                        .copied()
                        .unwrap_or((Left, none));
                    presents = matches!(code, Left | Right | Up | Down | Home | End);
                    press(&mut draft, code, held);
                }
            }
            // P2: what only shows or moves changes no byte and no range.
            if presents {
                debug_assert_eq!(standing(&draft), was, "case {case}");
            }
            sound(&draft, case);
        }
    }
    debug_assert!(folds > 2000, "{folds}");
    Ok(())
}

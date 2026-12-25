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

/// The first property that does not hold after a key, in words.
fn unsound(draft: &Draft) -> Option<String> {
    let mut after = 0;
    for block in &draft.blocks.list {
        if after > block.from || block.from >= block.to {
            return Some(format!("order: {:?}", draft.blocks.list));
        }
        after = block.to;
        let Some(text) = draft.text.get(block.from..block.to) else {
            return Some(format!("outside the text: {block:?}"));
        };
        let mut counted = *block;
        counted.count(text);
        if *block != counted {
            return Some(format!("counted wrong: {block:?}"));
        }
        if block.folded && block.from < draft.cursor && draft.cursor < block.to {
            return Some(format!("the cursor is inside {block:?}"));
        }
    }
    if !draft.text.is_char_boundary(draft.cursor) {
        return Some(format!("inside a letter: {}", draft.cursor));
    }
    if draft.seen().len() != draft.text.len() {
        return Some("the keys walk another length".to_owned());
    }
    let on = draft.blocks.on && draft.blocks.starting(draft.cursor).is_none();
    on.then(|| "on nothing".to_owned())
}

/// The text and every block's range.
fn standing(draft: &Draft) -> (String, Vec<(usize, usize)>) {
    let ranges = draft.blocks.list.iter().map(|b| (b.from, b.to));
    (draft.text.clone(), ranges.collect())
}

/// The number and text of every folded block.
fn words(draft: &Draft) -> Vec<(usize, String)> {
    (draft.blocks.list.iter())
        .filter(|block| block.folded)
        .map(|block| {
            let text = draft.text.get(block.from..block.to);
            (block.number, text.unwrap_or_default().to_owned())
        })
        .collect()
}

/// Where `after` differs from `before`: one range of each, the rest the same.
fn changed(before: &str, after: &str) -> (usize, usize) {
    let (old, new) = (before.as_bytes(), after.as_bytes());
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = (old.iter().rev().zip(new.iter().rev()))
        .take_while(|(a, b)| a == b)
        .count()
        .min(old.len().min(new.len()).saturating_sub(head));
    (
        old.len().saturating_sub(head + tail),
        new.len().saturating_sub(head + tail),
    )
}

/// The folded paste of `old` that a key took a part of: each stands whole
/// afterwards, or the edit was at least as long as it.
fn part_taken(old: &[(usize, String)], draft: &Draft, gone: usize) -> Option<usize> {
    let now = &draft.blocks.list;
    let lost =
        old.iter().find(
            |(number, text)| match now.iter().find(|block| block.number == *number) {
                Some(block) => draft.text.get(block.from..block.to) != Some(text.as_str()),
                None => gone < text.len(),
            },
        );
    lost.map(|(number, _)| *number)
}

const PASTES: [&str; 5] = [
    LOG,
    "\n\n\n\n\n\n\n\n",
    "e\u{301}界\n1\n2\n3\n4\n5\n6",
    "word ",
    "\u{301}é\n\n\n\n\n\n\n\\",
];

/// What the seeded test does: a key, a paste, or a row taken from the file
/// list.
#[derive(Clone, Copy, Debug)]
enum Step {
    Key(KeyCode, KeyModifiers),
    Paste(&'static str),
    Take,
    GoInto,
    /// A folded paste cut down to so many bytes: unfolded, deleted from its
    /// start, folded.
    Small(usize),
}

fn steps() -> Vec<Step> {
    use KeyCode::{Backspace, Char, Delete, Down, End, Enter, Home, Left, Right, Tab, Up};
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
        (Char('@'), none),
        (Char('\\'), none),
        (Enter, none),
        (Enter, alt),
        (Tab, none),
    ];
    let keys = keys.into_iter().map(|(code, held)| Step::Key(code, held));
    let pastes = PASTES.into_iter().map(Step::Paste);
    keys.chain(pastes)
        .chain([Step::Take, Step::GoInto, Step::Key(Tab, none)])
        .chain([Step::Small(1), Step::Small(2), Step::Small(3)])
        .collect()
}

/// Do `step`; true when it was one that only shows or moves.
fn run(draft: &mut Draft, step: Step) -> Result<bool, Refused> {
    match step {
        Step::Paste(text) => drop(draft.paste(text)?),
        Step::Take => {
            if let Some(word) = draft.word() {
                draft.take(&word, Picked::taken("src/a.rs"));
            }
        }
        Step::GoInto => {
            if let Some(word) = draft.word() {
                draft.go_into(&word, "src/");
            }
        }
        Step::Small(bytes) => {
            draft.paste("\n\n\n\n\n\n\né")?;
            plain(draft, KeyCode::Backspace);
            if draft.blocks.held(draft.cursor).is_some() && draft.tab() {
                let from = draft.cursor;
                let long = |draft: &Draft| {
                    let block = draft.blocks.list.iter().find(|b| b.from == from);
                    block.is_some_and(|b| b.to - b.from > bytes)
                };
                while long(draft) {
                    plain(draft, KeyCode::Delete);
                }
                draft.tab();
            }
        }
        Step::Key(KeyCode::Tab, _) => return Ok(draft.tab() || draft.escape()),
        Step::Key(code, held) => {
            press(draft, code, held);
            use KeyCode::{Down, End, Home, Left, Right, Up};
            return Ok(matches!(code, Left | Right | Up | Down | Home | End));
        }
    }
    Ok(false)
}

/// The text a prompt without blocks holds after the same letters, or paste,
/// at the same place; none for a step that is not one of those.
fn plainly(draft: &Draft, step: Step) -> Result<Option<String>, Refused> {
    let put = match step {
        Step::Paste(text) => text.to_owned(),
        Step::Key(KeyCode::Char(letter), KeyModifiers::NONE) => letter.to_string(),
        _ => return Ok(None),
    };
    let at = draft
        .blocks
        .held(draft.cursor)
        .map_or(draft.cursor, |b| b.to);
    let mut plain = Draft::default();
    plain.insert(&draft.text)?;
    plain.cursor = at;
    plain.insert(&put)?;
    Ok(Some(plain.text))
}

#[test]
fn any_keys_keep_the_blocks_sound() -> Result<(), Refused> {
    let steps = steps();
    let mut rng = Rng(1464);
    let mut folds = 0_usize;
    for case in 0..3000 {
        let mut draft = Draft::default();
        for _ in 0..40 {
            let Some(&step) = steps.get(rng.below(steps.len())) else {
                continue;
            };
            let (was, old) = (standing(&draft), words(&draft));
            let plain = plainly(&draft, step)?;
            let presents = run(&mut draft, step)?;
            folds += usize::from(matches!(step, Step::Paste(_)));
            assert_eq!(unsound(&draft), None, "case {case}: {step:?}");
            // P2: what only shows or moves changes no byte and no range.
            if presents {
                assert_eq!(standing(&draft), was, "case {case}: {step:?}");
            }
            if let Some(plain) = plain {
                assert_eq!(draft.text, plain, "case {case}: {step:?}");
            }
            // P3: an edit takes a folded paste whole or not at all.
            let (gone, _) = changed(&was.0, &draft.text);
            let part = part_taken(&old, &draft, gone);
            assert_eq!(part, None, "case {case}: {step:?} from {:?}", was.0);
        }
    }
    assert!(folds > 2000, "{folds}");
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

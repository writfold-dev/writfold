//! P2 to P4 over sequences of keys, pastes and moves.
use super::*;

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

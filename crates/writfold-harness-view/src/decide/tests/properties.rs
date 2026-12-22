//! Properties over many queues and key sequences, from a fixed seed: each
//! fails when its rule is broken.
use super::super::*;
use super::{Reader, ask, plain, query, room};
use draft::Row;

/// A small fixed generator: the same sequences every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = (self.0.wrapping_mul(6_364_136_223_846_793_005)).wrapping_add(1);
        usize::try_from(self.0 >> 33).unwrap_or(0) % sides.max(1)
    }
}

fn request(dice: &mut Dice, id: u64) -> AskRow {
    match dice.roll(6) {
        0 => query(id, false, true),
        1 => query(id, true, true),
        2 => {
            let mut row = plain(id);
            row.detail.rung = "no sandbox".into();
            row
        }
        3 => ask(id, &"long ".repeat(200), None),
        _ => plain(id),
    }
}

fn queue(dice: &mut Dice) -> Vec<AskRow> {
    let len = 1 + dice.roll(4);
    (1..).take(len).map(|id| request(dice, id)).collect()
}

const KEYS: [Key; 17] = [
    Key::Up,
    Key::Down,
    Key::Left,
    Key::Right,
    Key::Next,
    Key::Prev,
    Key::Enter,
    Key::Esc,
    Key::Yes,
    Key::No,
    Key::Other,
    Key::Digit(1),
    Key::Digit(2),
    Key::Digit(3),
    Key::Digit(4),
    Key::Char(' '),
    Key::Click(3),
];

fn any(dice: &mut Dice) -> Key {
    KEYS.get(dice.roll(KEYS.len())).cloned().unwrap_or(Key::Up)
}

fn approves(reply: &Reply) -> bool {
    reply.choice.is_none() && reply.answer != Answer::Refuse
}

#[test]
fn enter_alone_never_approves() {
    let mut dice = Dice(1);
    for _ in 0..300 {
        let asks = queue(&mut dice);
        let mut reader = Reader::new(&asks, false);
        for press in 0..30 {
            let replies = reader.press(Key::Enter, &asks);
            assert!(!replies.iter().any(approves), "press {press}: {replies:?}");
        }
    }
}

#[test]
fn an_arrival_changes_nothing_about_the_next_key() {
    let mut dice = Dice(2);
    for _ in 0..3_000 {
        let asks = queue(&mut dice);
        let mut reader = Reader::new(&asks, false);
        for _ in 0..dice.roll(12) {
            let key = any(&mut dice);
            if !reader.press(key, &asks).is_empty() {
                break;
            }
        }
        let mut more = asks.clone();
        more.push(request(&mut dice, 99));
        let mut after = reader.boxed.clone();
        after.sync(&more);
        after.laid(&more, room(80));
        let key = any(&mut dice);
        let without = reader.boxed.key(key.clone(), &asks);
        let with = after.key(key.clone(), &more);
        assert_eq!(without, with, "{key:?} {:?}", reader.boxed);
    }
}

#[test]
fn no_approval_comes_without_y_1_or_enter_on_yes() {
    let mut dice = Dice(3);
    for _ in 0..600 {
        let asks = queue(&mut dice);
        let mut reader = Reader::new(&asks, false);
        for _ in 0..60 {
            let key = any(&mut dice);
            let on_yes = reader.row(&asks) == Some(Row::Yes);
            let press = matches!(key, Key::Enter | Key::Click(_));
            if matches!(key, Key::Yes | Key::Digit(1)) || (press && on_yes) {
                continue;
            }
            let replies = reader.press(key.clone(), &asks);
            assert!(!replies.iter().any(approves), "{key:?}: {replies:?}");
        }
    }
}

#[test]
fn submit_sends_the_kept_entries_once_each_as_review_had_them() {
    let mut dice = Dice(4);
    let mut submitted = 0;
    for _ in 0..2_000 {
        let asks = queue(&mut dice);
        let mut reader = Reader::new(&asks, false);
        let mut sent = Vec::new();
        for _ in 0..60 {
            let review = reader.boxed.open == Tab::Review;
            let kept: Vec<Reply> = (reader.boxed.drafts.iter())
                .filter_map(|draft| draft.kept.clone())
                .collect();
            let replies = reader.press(any(&mut dice), &asks);
            if reader.boxed.keeping && !replies.is_empty() {
                assert!(review, "sent from outside Review");
                assert_eq!(replies, kept);
                submitted += 1;
            }
            for reply in &replies {
                let of = asks.iter().find(|ask| ask.request == reply.request);
                if reply.choice.is_none() {
                    assert_eq!(of.map(|a| &a.detail.digest), Some(&reply.digest));
                }
                assert!(!sent.contains(&reply.request), "twice: {reply:?}");
                sent.push(reply.request);
            }
        }
    }
    assert!(submitted > 50, "{submitted} submits were tried");
}

/// The rows joined give the exact text: a row that wraps says so, a line
/// break of the command's own does not, and a written `\n` stays.
#[test]
fn the_command_is_whole_at_any_width() {
    let letters = ['a', ' ', '\\', 'n', '\n', '界', '-'];
    let measure: crate::layout::Measure = |c| if c == '界' { 2 } else { 1 };
    let mut dice = Dice(5);
    for _ in 0..2_000 {
        let len = dice.roll(300);
        let text: String = (0..len)
            .filter_map(|_| letters.get(dice.roll(letters.len())))
            .collect();
        let width = 2 + dice.roll(90);
        let mut joined = String::new();
        for (index, row) in command_lines(&text, width, measure).iter().enumerate() {
            if index > 0 && !row.wrapped {
                joined.push('\n');
            }
            joined.push_str(&row.text);
            assert!(row.text.chars().map(measure).sum::<usize>() <= width);
        }
        assert_eq!(joined, text, "width {width}");
    }
}

#[test]
fn tabs_and_hints_fit_any_width_and_the_open_tab_shows() {
    let mut dice = Dice(6);
    for _ in 0..600 {
        let len = 1 + dice.roll(9);
        let asks: Vec<AskRow> = (1..).take(len).map(|id| request(&mut dice, id)).collect();
        let mut reader = Reader::new(&asks, false);
        for _ in 0..dice.roll(14) {
            reader.press(any(&mut dice), &asks);
        }
        let width = 40 + dice.roll(80);
        let name = |_| "main/reviewer".to_owned();
        let painted = reader.boxed.paint(&asks, &name, room(width));
        for line in &painted.lines {
            assert!(line.text.chars().count() <= width, "{width}: {}", line.text);
        }
        let tabs = painted.lines.first().cloned();
        let tabs = tabs.unwrap_or_else(|| crate::line::Line::new(crate::line::Tone::Plain, ""));
        let open = tabs
            .runs()
            .any(|(tone, text)| tone == crate::line::Tone::TabOpen && text.ends_with("  "));
        assert!(open, "{width}: {}", tabs.text);
        // Nothing under the tabs is cut: it wraps.
        for line in painted.lines.iter().skip(1) {
            assert!(!line.text.ends_with('…'), "{width}: {}", line.text);
        }
    }
}

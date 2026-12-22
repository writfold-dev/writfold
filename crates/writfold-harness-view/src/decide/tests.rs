//! The decision box's reducer: when it takes keys, what each answers, and
//! that a command is read before it is allowed.
use super::*;
use draft::Row;
use writfold_harness::{id::AgentId, question::Question};

mod properties;
mod several;

pub(super) fn ask(id: u64, subject: &str, argv: Option<&[&str]>) -> AskRow {
    AskRow {
        request: RequestId(id),
        agent: AgentId(1),
        tool: "shell".into(),
        subject: subject.into(),
        argv: argv.map(|words| words.iter().map(|w| (*w).to_owned()).collect()),
        question: None,
        detail: Default::default(),
    }
}

pub(super) fn plain(id: u64) -> AskRow {
    let mut row = ask(
        id,
        "git push upstream main",
        Some(&["git", "push", "upstream", "main"]),
    );
    row.detail.rung = "the network".into();
    row.detail.digest = format!("sha256:{id}");
    row
}

pub(super) fn query(id: u64, many: bool, typed: bool) -> AskRow {
    AskRow {
        tool: "ask".into(),
        subject: "Which default?".into(),
        argv: None,
        question: Some(Question {
            text: "Which default?".into(),
            options: vec![
                ("1 ms".into(), "fast".into()),
                ("5 ms".into(), "old".into()),
                ("50 ms".into(), "safe".into()),
            ],
            many,
            typed,
            grant: false,
        }),
        ..plain(id)
    }
}

pub(super) fn room(width: usize) -> crate::layout::Room {
    crate::layout::Room {
        draw: crate::markdown::Draw::Full,
        width,
        measure: |_| 1,
    }
}

/// An operator who reads before pressing: the clock of the frames.
pub(super) struct Reader {
    pub boxed: Box,
    pub now: u64,
}

impl Reader {
    pub fn new(asks: &[AskRow], held: bool) -> Self {
        let mut reader = Reader {
            boxed: Box::new(asks, held),
            now: 0,
        };
        reader.read(asks);
        reader
    }

    /// A frame is painted and looked at for long enough.
    pub fn read(&mut self, asks: &[AskRow]) {
        self.boxed.laid(asks, room(80));
        self.boxed.tick(self.now, true);
        self.now += ARM_MS;
        self.boxed.tick(self.now, false);
    }

    pub fn press(&mut self, key: Key, asks: &[AskRow]) -> Vec<Reply> {
        let replies = self.boxed.key(key, asks);
        self.read(asks);
        replies
    }

    pub fn row(&self, asks: &[AskRow]) -> Option<Row> {
        self.boxed.draft()?.row(self.boxed.asked(asks)?)
    }
}

/// What one key on a fresh box answers: the answer and the words.
fn answered(asks: &[AskRow], keys: &[Key]) -> Vec<(Answer, Option<String>)> {
    let mut reader = Reader::new(asks, false);
    (keys.iter())
        .flat_map(|key| reader.press(key.clone(), asks))
        .map(|reply| (reply.answer, reply.said))
        .collect()
}

#[test]
fn a_box_takes_no_key_until_300_ms_after_its_first_frame() {
    let asks = [plain(1)];
    let mut boxed = Box::new(&asks, false);
    boxed.tick(5_000, false);
    assert!(!boxed.armed(), "not drawn yet");
    boxed.tick(5_000, true);
    boxed.laid(&asks, room(80));
    assert_eq!(boxed.key(Key::Yes, &asks), [], "the first frame itself");
    boxed.tick(5_000 + ARM_MS - 1, false);
    assert_eq!(boxed.key(Key::Yes, &asks), []);
    boxed.tick(5_000 + ARM_MS, false);
    assert_eq!(boxed.key(Key::Yes, &asks).len(), 1);
}

/// #970: a line typed across the moment a request is raised answers
/// nothing, however slowly its letters come within the quiet time.
#[test]
fn keys_typed_into_the_prompt_keep_the_box_from_arming() {
    let asks = [plain(1)];
    let mut boxed = Box::new(&asks, false);
    boxed.laid(&asks, room(80));
    boxed.tick(1_000, true);
    for (letter, at) in "say why".chars().zip((1_100..).step_by(900)) {
        boxed.tick(at, false);
        assert!(!boxed.armed(), "{letter} at {at}");
        assert_eq!(boxed.key(Key::Char(letter), &asks), []);
        boxed.typed_into_prompt(at);
    }
    let last = 1_100 + 6 * 900;
    boxed.tick(last + QUIET_MS - 1, false);
    assert!(!boxed.armed());
    boxed.tick(last + QUIET_MS, false);
    assert!(boxed.armed());
}

/// With a draft in the prompt a letter or a digit only moves the focus;
/// Enter then answers.
#[test]
fn over_a_draft_a_letter_only_moves_the_focus() {
    let asks = [plain(1)];
    for (key, row) in [
        (Key::Yes, Row::Yes),
        (Key::Digit(1), Row::Yes),
        (Key::Digit(2), Row::No),
        (Key::No, Row::No),
        (Key::Digit(4), Row::Wider),
    ] {
        let mut reader = Reader::new(&asks, true);
        assert_eq!(reader.press(key.clone(), &asks), [], "{key:?}");
        assert_eq!(reader.row(&asks), Some(row), "{key:?}");
        assert_eq!(reader.boxed.draft().map(|d| d.ticked), Some(false));
    }
    let keys = [Key::Yes, Key::Enter];
    let mut reader = Reader::new(&asks, true);
    let replies: Vec<Reply> = (keys.into_iter())
        .flat_map(|key| reader.press(key, &asks))
        .collect();
    assert_eq!(replies.len(), 1);
}

/// A call outside the sandbox and a publish are never approved by one key.
#[test]
fn outside_and_publishing_take_a_second_key() {
    for rung in ["no sandbox", "publishing, outside the sandbox"] {
        let mut row = plain(1);
        row.detail.rung = rung.into();
        let asks = [row];
        for key in [Key::Yes, Key::Digit(1), Key::Char('y')] {
            assert_eq!(answered(&asks, &[key]), [], "{rung}");
        }
        assert_eq!(
            answered(&asks, &[Key::Yes, Key::Enter]),
            [(Answer::Once, None)]
        );
    }
}

#[test]
fn focus_starts_on_no_and_enter_refuses() {
    let asks = [plain(1)];
    assert_eq!(Reader::new(&asks, false).row(&asks), Some(Row::No));
    assert_eq!(answered(&asks, &[Key::Enter]), [(Answer::Refuse, None)]);
}

#[test]
fn each_key_answers_what_the_table_says() {
    let asks = [plain(1)];
    let one = |key| answered(&asks, &[key]);
    assert_eq!(one(Key::Digit(1)), [(Answer::Once, None)]);
    assert_eq!(one(Key::Yes), [(Answer::Once, None)]);
    assert_eq!(one(Key::Digit(2)), [(Answer::Refuse, None)]);
    assert_eq!(one(Key::No), [(Answer::Refuse, None)]);
    assert_eq!(one(Key::Esc), [(Answer::Refuse, None)]);
    for quiet in [
        Key::Digit(3),
        Key::Digit(4),
        Key::Digit(9),
        Key::Up,
        Key::Down,
        Key::Left,
        Key::Right,
        Key::Char(' '),
        Key::Other,
    ] {
        assert_eq!(one(quiet.clone()), [], "{quiet:?}");
    }
}

/// #905: a digit on Other waits for the words; an empty Other is a No.
#[test]
fn other_waits_for_its_words_and_carries_them() {
    let asks = [plain(1)];
    for to_other in [Key::Digit(3), Key::Other] {
        let keys = [to_other, Key::Enter];
        assert_eq!(answered(&asks, &keys), [(Answer::Refuse, None)]);
    }
    let mut keys = vec![Key::Other];
    keys.extend("use 2 stashes".chars().map(Key::Char));
    keys.extend([Key::Digit(1), Key::Left, Key::Backspace, Key::Enter]);
    assert_eq!(
        answered(&asks, &keys),
        [(Answer::Refuse, Some("use 2 stashes".into()))]
    );
}

#[test]
fn a_tick_approves_nothing_and_goes_only_with_yes() {
    let asks = [plain(1)];
    for tick in [
        vec![Key::Digit(4)],
        vec![Key::Down, Key::Down, Key::Char(' ')],
        vec![Key::Down, Key::Down, Key::Enter],
    ] {
        assert_eq!(answered(&asks, &tick), [], "{tick:?}");
        let with = |last| answered(&asks, &[tick.clone(), vec![last]].concat());
        assert_eq!(with(Key::Yes), [(Answer::Session, None)]);
        assert_eq!(with(Key::No), [(Answer::Refuse, None)]);
        assert_eq!(with(Key::Esc), [(Answer::Refuse, None)]);
    }
}

#[test]
fn this_command_covers_two_words_and_brackets_change_it() {
    let asks = [plain(1)];
    let words = |keys: &[Key]| {
        let mut reader = Reader::new(&asks, false);
        (keys.iter())
            .flat_map(|key| reader.press(key.clone(), &asks))
            .map(|reply| reply.words)
            .last()
    };
    let longer = [Key::Longer, Key::Longer, Key::Longer, Key::Digit(4)];
    assert_eq!(words(&[longer.as_slice(), &[Key::Yes]].concat()), Some(4));
    let shorter = [Key::Shorter, Key::Digit(4), Key::Yes];
    assert_eq!(words(&shorter), Some(FIRST_WORDS));
}

#[test]
fn a_command_that_is_not_plain_offers_nothing_wider() {
    assert!(!draft::wider(&ask(1, "git push; rm -rf x", None)));
    assert!(!draft::wider(&ask(1, "ls", Some(&["ls"]))));
    assert!(draft::wider(&plain(1)));
}

#[test]
fn a_long_command_is_read_to_its_last_row_before_it_can_be_allowed() {
    let asks = [ask(1, &format!("echo {}", "word ".repeat(120)), None)];
    let mut reader = Reader::new(&asks, false);
    for key in [Key::Yes, Key::Digit(1)] {
        assert_eq!(reader.press(key, &asks), [], "allowing waits for the end");
    }
    let mut steps = 0;
    while !reader.boxed.draft().is_some_and(|d| d.seen_end) && steps < 100 {
        reader.press(Key::Down, &asks);
        steps += 1;
    }
    let replies = reader.press(Key::Yes, &asks);
    assert_eq!(replies.first().map(|r| r.answer), Some(Answer::Once));
    assert_eq!(
        answered(&asks, &[Key::Esc]).len(),
        1,
        "refusing never waits"
    );
}

#[test]
fn a_command_is_shown_as_bytes_with_control_characters_escaped() {
    assert_eq!(escape("a\u{1b}[2Jb"), "a\\x1b[2Jb");
    assert_eq!(escape("x\u{202e}y"), "x\\u{202e}y");
    assert_eq!(escape("a\nb\tc"), "a\\nb\\tc");
    assert_eq!(escape("plain 界"), "plain 界");
    let rows = command_rows(&"a".repeat(25), 10, |_| 1);
    assert_eq!(rows.join(""), "a".repeat(25), "nothing is cut");
}

#[test]
fn a_click_focuses_and_a_second_confirms() {
    let asks = [plain(1)];
    assert_eq!(answered(&asks, &[Key::Click(0)]), []);
    let twice = [Key::Click(0), Key::Click(0)];
    assert_eq!(answered(&asks, &twice), [(Answer::Once, None)]);
}

#[test]
fn an_answer_names_its_request_and_the_digest_shown() {
    let asks = [plain(7)];
    let mut reader = Reader::new(&asks, false);
    let replies = reader.press(Key::Yes, &asks);
    let named: Vec<_> = (replies.iter())
        .map(|r| (r.request, r.digest.as_str()))
        .collect();
    assert_eq!(named, [(RequestId(7), "sha256:7")]);
    assert_eq!(reader.press(Key::Yes, &asks), [], "sent once");
}

fn chose(row: &AskRow, keys: &[Key]) -> Option<Choice> {
    let asks = [row.clone()];
    let mut reader = Reader::new(&asks, false);
    (keys.iter())
        .flat_map(|key| reader.press(key.clone(), &asks))
        .last()
        .and_then(|reply| reply.choice)
}

#[test]
fn a_question_starts_on_its_first_row_and_a_digit_picks_one() {
    let row = query(1, false, true);
    let picks = |n| Some(Choice::Picks(vec![n]));
    assert_eq!(chose(&row, &[Key::Digit(2)]), picks(2));
    assert_eq!(chose(&row, &[Key::Enter]), picks(1));
    assert_eq!(chose(&row, &[Key::Down, Key::Enter]), picks(2));
    assert_eq!(chose(&row, &[Key::Digit(9)]), None);
    assert_eq!(chose(&row, &[Key::Esc]), Some(Choice::Dismissed));
    assert_eq!(chose(&row, &[Key::Yes]), None, "y answers no question");
}

#[test]
fn several_are_ticked_and_enter_with_none_ticked_sends_nothing() {
    let row = query(1, true, false);
    assert_eq!(chose(&row, &[Key::Enter]), None);
    let keys = [Key::Digit(3), Key::Digit(1), Key::Enter];
    assert_eq!(chose(&row, &keys), Some(Choice::Picks(vec![1, 3])));
    let again = [Key::Digit(1), Key::Digit(1), Key::Enter];
    assert_eq!(chose(&row, &again), None);
    let space = [Key::Down, Key::Char(' '), Key::Enter];
    assert_eq!(chose(&row, &space), Some(Choice::Picks(vec![2])));
}

#[test]
fn a_question_takes_typed_words_only_where_typing_was_offered() {
    let row = query(1, false, true);
    let mut keys = vec![Key::Other];
    keys.extend("7 ms".chars().map(Key::Char));
    keys.push(Key::Enter);
    assert_eq!(chose(&row, &keys), Some(Choice::Typed("7 ms".into())));
    assert_eq!(
        chose(&row, &[Key::Other, Key::Enter]),
        None,
        "nothing typed"
    );
    let closed = query(1, false, false);
    assert_eq!(
        chose(&closed, &[Key::Other, Key::Char('x'), Key::Enter]),
        Some(Choice::Picks(vec![1]))
    );
}

#[test]
fn the_whole_request_shows_every_row_of_a_long_command_and_the_digest() {
    let words: Vec<String> = (0..60).map(|n| format!("--flag-number-{n}")).collect();
    let mut row = ask(1, &format!("cargo test {}", words.join(" ")), None);
    row.detail.why = Some("it needs the toolchain".into());
    row.detail.read = vec!["/usr/share/a".into(), "/opt/b".into()];
    row.detail.digest = "sha256:abc123".into();
    let rows: Vec<String> = (whole(&row, "main", room(40)).into_iter())
        .map(|l| l.text)
        .collect();
    let text = rows.join("\n");
    assert!(rows.iter().all(|r| r.chars().count() <= 40), "{rows:?}");
    // Nothing is windowed: the command's last words are there.
    assert!(text.contains("--flag-number-59"), "{text}");
    assert!(text.contains("it needs the toolchain") && text.contains("/opt/b"));
    assert!(text.contains("sha256:abc123"));
    assert!(rows.len() > WINDOW + 4, "more rows than the box's window");
}

#[test]
fn the_whole_question_shows_every_option_with_its_line() {
    let rows: Vec<String> = (whole(&query(1, false, true), "main", room(60)).into_iter())
        .map(|l| l.text)
        .collect();
    let text = rows.join("\n");
    assert!(
        text.contains("1. 1 ms") && text.contains("fast") && text.contains("3. 50 ms"),
        "{text}"
    );
}

/// The folders have a checkbox of their own (#981): it is sent with Yes,
/// with or without words ticked, and never with No.
#[test]
fn the_folders_box_is_sent_with_yes_and_never_with_no() {
    let mut row = plain(1);
    row.detail.offered = vec!["/h/.rustup".into()];
    let asks = [row];
    let sent = |keys: &[Key]| {
        let mut reader = Reader::new(&asks, false);
        let replies = keys.iter().flat_map(|key| reader.press(key.clone(), &asks));
        replies
            .map(|reply| (reply.answer, reply.folders))
            .collect::<Vec<_>>()
    };
    assert_eq!(sent(&[Key::Yes]), [(Answer::Once, false)]);
    assert_eq!(sent(&[Key::Digit(5), Key::Yes]), [(Answer::Once, true)]);
    assert_eq!(
        sent(&[Key::Digit(4), Key::Digit(5), Key::Yes]),
        [(Answer::Session, true)]
    );
    assert_eq!(sent(&[Key::Digit(5), Key::No]), [(Answer::Refuse, false)]);
}

fn folder(id: u64) -> AskRow {
    let mut row = query(id, false, false);
    row.tool = "roots".into();
    row.question = Some(Question {
        text: "gh is installed at ~/.local/bin, which commands cannot see. Show that folder \
               read-only in this project, until you remove it?"
            .into(),
        options: vec![
            (
                "Yes".into(),
                "kept in ~/.config/writfold/added-tool-roots".into(),
            ),
            ("No".into(), "not now".into()),
        ],
        many: false,
        typed: false,
        grant: true,
    });
    row
}

/// A grant (#956) starts on no, and no single key says yes.
#[test]
fn a_grant_starts_on_no_and_takes_enter_on_yes() {
    let row = folder(1);
    let yes = Some(Choice::Picks(vec![1]));
    for keys in [
        &[Key::Enter][..],
        &[Key::Esc],
        &[Key::Char('n')],
        &[Key::Digit(2)],
    ] {
        assert_eq!(chose(&row, keys), Some(Choice::Dismissed), "{keys:?}");
    }
    for keys in [&[Key::Digit(1)][..], &[Key::Char('y')]] {
        assert_eq!(chose(&row, keys), None, "{keys:?}");
    }
    assert_eq!(chose(&row, &[Key::Char('y'), Key::Enter]), yes);
    assert_eq!(chose(&row, &[Key::Digit(1), Key::Enter]), yes);
}

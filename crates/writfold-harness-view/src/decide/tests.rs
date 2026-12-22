//! The decision box's reducer: when it takes keys, what each answers, and
//! that a command is read before it is allowed.
use super::*;
use writfold_harness::{id::AgentId, question::Choice};

fn ask(subject: &str, argv: Option<&[&str]>) -> AskRow {
    AskRow {
        request: RequestId(1),
        agent: AgentId(1),
        tool: "shell".into(),
        subject: subject.into(),
        argv: argv.map(|words| words.iter().map(|w| (*w).to_owned()).collect()),
        question: None,
        detail: Default::default(),
    }
}

fn plain() -> AskRow {
    ask(
        "git push upstream main",
        Some(&["git", "push", "upstream", "main"]),
    )
}

/// A box that has been drawn and is past its arming time.
fn armed(row: &AskRow) -> Box {
    let mut boxed = Box::new(row.request, row);
    boxed.tick(1_000, true);
    boxed.tick(1_000 + ARM_MS, false);
    boxed.laid(1);
    boxed
}

#[test]
fn a_box_takes_no_key_until_300_ms_after_its_first_frame() {
    let row = plain();
    let mut boxed = Box::new(row.request, &row);
    boxed.tick(5_000, false);
    assert!(!boxed.armed(), "not drawn yet");
    boxed.tick(5_000, true);
    boxed.laid(1);
    assert_eq!(boxed.key(Key::Yes, &row), None, "the first frame itself");
    boxed.tick(5_000 + ARM_MS - 1, false);
    assert_eq!(boxed.key(Key::Yes, &row), None);
    boxed.tick(5_000 + ARM_MS, false);
    assert!(boxed.key(Key::Yes, &row).is_some());
}

#[test]
fn focus_starts_on_no_and_enter_refuses() {
    let row = plain();
    let mut boxed = armed(&row);
    assert_eq!(Box::rows_of(&row)[boxed.focus], Row::No);
    let reply = boxed.key(Key::Enter, &row);
    assert_eq!(reply.map(|r| r.answer), Some(Answer::Refuse));
}

#[test]
fn each_key_answers_what_the_table_says() {
    let row = plain();
    let answer = |key| armed(&row).key(key, &row).map(|r| (r.answer, r.said));
    assert_eq!(answer(Key::Digit(1)), Some((Answer::Once, None)));
    assert_eq!(answer(Key::Yes), Some((Answer::Once, None)));
    assert_eq!(answer(Key::Digit(2)), Some((Answer::Session, None)));
    assert_eq!(answer(Key::Digit(3)), Some((Answer::Refuse, None)));
    assert_eq!(answer(Key::No), Some((Answer::Refuse, None)));
    assert_eq!(answer(Key::Esc), Some((Answer::Refuse, None)));
    assert_eq!(answer(Key::Digit(9)), None);
    assert_eq!(answer(Key::Up), None, "moving answers nothing");
    assert_eq!(answer(Key::Down), None);
}

/// #905: a digit on the row that takes words refused at once, and the words
/// that followed were sent as a prompt.
#[test]
fn a_digit_on_the_row_that_takes_words_waits_for_them() {
    for (row, digit) in [(plain(), 4), (ask("git push; x", None), 3)] {
        let mut boxed = armed(&row);
        assert_eq!(boxed.key(Key::Digit(digit), &row), None);
        assert!(boxed.typing(&row));
        let empty = boxed.clone().key(Key::Enter, &row);
        assert_eq!(
            empty.map(|r| (r.answer, r.said)),
            Some((Answer::Refuse, None))
        );
        for letter in "no 2".chars() {
            assert_eq!(boxed.key(Key::Char(letter), &row), None);
        }
        let said = boxed.key(Key::Enter, &row).and_then(|reply| reply.said);
        assert_eq!(said.as_deref(), Some("no 2"));
    }
}

#[test]
fn the_hints_are_the_keys_this_box_has() {
    let said = |boxed: &Box, row: &AskRow| {
        let hints = crate::status::hints(crate::status::Held::Decide(boxed.held(row)));
        hints
            .iter()
            .map(crate::status::Hint::text)
            .collect::<Vec<_>>()
            .join(" · ")
    };
    let three = ask("git push; x", None);
    assert_eq!(
        said(&armed(&three), &three),
        "↑↓ move · enter confirm · 1-3 choose · y yes · n no · esc no"
    );
    let row = plain();
    let mut boxed = armed(&row);
    boxed.key(Key::Up, &row);
    assert_eq!(
        said(&boxed, &row),
        "↑↓ move · enter confirm · 1-4 choose · [ fewer · ] more words · y yes · n no · esc no"
    );
    boxed.key(Key::Tab, &row);
    assert_eq!(said(&boxed, &row), "enter send · ↑ back · esc no");
    let question = query(false, false);
    let of = question
        .question
        .as_ref()
        .map_or(0, |asked| asked.options.len());
    assert_eq!(
        said(&armed(&question), &question),
        format!("↑↓ move · enter confirm · 1-{of} choose · esc dismiss")
    );
}

#[test]
fn a_reply_names_the_request_the_box_was_opened_on() {
    let row = plain();
    let mut boxed = armed(&row);
    let other = AskRow {
        request: RequestId(2),
        ..plain()
    };
    assert_eq!(
        boxed.key(Key::Yes, &other),
        None,
        "a key for another request"
    );
    assert_eq!(
        boxed.key(Key::Yes, &row).map(|r| r.request),
        Some(RequestId(1))
    );
}

#[test]
fn the_typed_row_takes_letters_and_digits_as_text_and_carries_them() {
    let row = plain();
    let mut boxed = armed(&row);
    assert_eq!(boxed.key(Key::Tab, &row), None);
    assert!(boxed.typing(&row));
    for letter in "use 2 stashes".chars() {
        assert_eq!(boxed.key(Key::Char(letter), &row), None);
    }
    assert_eq!(
        boxed.key(Key::Digit(1), &row),
        None,
        "the edge sends a digit there as a letter"
    );
    boxed.key(Key::Backspace, &row);
    let reply = boxed.key(Key::Enter, &row);
    assert_eq!(
        reply.map(|r| (r.answer, r.said)),
        Some((Answer::Refuse, Some("use 2 stashe".into())))
    );
}

#[test]
fn a_command_that_is_not_plain_offers_no_session_answer() {
    let row = ask("git push; rm -rf x", None);
    assert_eq!(Box::rows_of(&row), [Row::Once, Row::No, Row::Say]);
    let one_word = ask("ls", Some(&["ls"]));
    assert_eq!(Box::rows_of(&one_word), [Row::Once, Row::No, Row::Say]);
}

#[test]
fn a_session_answer_covers_two_words_and_brackets_change_it() {
    let row = plain();
    let mut boxed = armed(&row);
    boxed.key(Key::Longer, &row);
    boxed.key(Key::Longer, &row);
    boxed.key(Key::Longer, &row);
    let reply = boxed.key(Key::Digit(2), &row);
    assert_eq!(
        reply.map(|r| r.words),
        Some(4),
        "no more than the command has"
    );
    let mut boxed = armed(&row);
    boxed.key(Key::Shorter, &row);
    assert_eq!(
        boxed.key(Key::Digit(2), &row).map(|r| r.words),
        Some(FIRST_WORDS)
    );
}

#[test]
fn a_long_command_is_read_to_its_last_row_before_it_can_be_allowed() {
    let long = format!("echo {}", "word ".repeat(60));
    let row = ask(&long, None);
    let rows = command_rows(&long, 40, |_| 1);
    assert!(rows.len() > WINDOW);
    let mut boxed = Box::new(row.request, &row);
    boxed.tick(0, true);
    boxed.tick(ARM_MS, false);
    boxed.laid(rows.len());
    assert!(!boxed.may_approve());
    assert_eq!(
        boxed.key(Key::Yes, &row),
        None,
        "allowing waits for the end"
    );
    assert_eq!(boxed.key(Key::Digit(1), &row), None);
    assert!(boxed.key(Key::Esc, &row).is_some(), "refusing never waits");
    let mut steps = 0;
    while !boxed.may_approve() && steps < 100 {
        boxed.key(Key::Down, &row);
        steps += 1;
    }
    assert!(boxed.may_approve());
    assert_eq!(
        boxed.key(Key::Yes, &row).map(|r| r.answer),
        Some(Answer::Once)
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
    let row = plain();
    let mut boxed = armed(&row);
    assert_eq!(boxed.key(Key::Click(0), &row), None);
    assert_eq!(boxed.focus, 0);
    assert_eq!(
        boxed.key(Key::Click(0), &row).map(|r| r.answer),
        Some(Answer::Once)
    );
}

fn query(many: bool, typed: bool) -> AskRow {
    AskRow {
        tool: "ask".into(),
        subject: "Which default?".into(),
        argv: None,
        question: Some(writfold_harness::question::Question {
            text: "Which default?".into(),
            options: vec![
                ("1 ms".into(), "fast".into()),
                ("5 ms".into(), "old".into()),
                ("50 ms".into(), "safe".into()),
            ],
            many,
            typed,
        }),
        ..plain()
    }
}

fn chose(row: &AskRow, keys: &[Key]) -> Option<Choice> {
    let mut boxed = armed(row);
    keys.iter()
        .filter_map(|key| boxed.key(key.clone(), row))
        .last()
        .and_then(|reply| reply.choice)
}

#[test]
fn a_question_starts_on_its_first_row_and_a_digit_picks_one() {
    let row = query(false, true);
    assert_eq!(armed(&row).focus, 0);
    assert_eq!(chose(&row, &[Key::Digit(2)]), Some(Choice::Picks(vec![2])));
    assert_eq!(chose(&row, &[Key::Enter]), Some(Choice::Picks(vec![1])));
    assert_eq!(
        chose(&row, &[Key::Down, Key::Enter]),
        Some(Choice::Picks(vec![2]))
    );
    assert_eq!(chose(&row, &[Key::Digit(9)]), None);
    assert_eq!(chose(&row, &[Key::Esc]), Some(Choice::Dismissed));
    assert_eq!(
        chose(&row, &[Key::Yes]),
        None,
        "y is not an answer to a question"
    );
}

#[test]
fn a_question_that_takes_several_toggles_and_enter_confirms_the_set() {
    let row = query(true, false);
    let keys = [Key::Digit(3), Key::Digit(1), Key::Enter];
    assert_eq!(chose(&row, &keys), Some(Choice::Picks(vec![1, 3])));
    let again = [Key::Digit(1), Key::Digit(1), Key::Enter];
    assert_eq!(
        chose(&row, &again),
        Some(Choice::Picks(vec![1])),
        "toggled off, nothing toggled: the focused row"
    );
    let space = [Key::Down, Key::Char(' '), Key::Enter];
    assert_eq!(chose(&row, &space), Some(Choice::Picks(vec![2])));
}

#[test]
fn a_question_takes_typed_words_only_where_typing_was_offered() {
    let row = query(false, true);
    let mut keys = vec![Key::Tab];
    keys.extend("7 ms".chars().map(Key::Char));
    keys.push(Key::Enter);
    assert_eq!(chose(&row, &keys), Some(Choice::Typed("7 ms".into())));
    assert_eq!(chose(&row, &[Key::Tab, Key::Enter]), None, "nothing typed");
    let closed = query(false, false);
    assert_eq!(
        chose(&closed, &[Key::Tab, Key::Char('x'), Key::Enter]),
        Some(Choice::Picks(vec![1]))
    );
}

#[test]
fn an_answer_carries_the_digest_of_what_the_box_showed() {
    let mut row = plain();
    row.detail.digest = "sha256:abc".into();
    let mut boxed = armed(&row);
    let reply = boxed.key(Key::Yes, &row);
    assert_eq!(reply.map(|r| r.digest), Some("sha256:abc".to_owned()));
}

#[test]
fn the_whole_request_shows_every_row_of_a_long_command_and_the_digest() {
    use crate::layout::Room;
    let words: Vec<String> = (0..60).map(|n| format!("--flag-number-{n}")).collect();
    let mut row = ask(&format!("cargo test {}", words.join(" ")), None);
    row.detail.why = Some("it needs the toolchain".into());
    row.detail.read = vec!["/usr/share/a".into(), "/opt/b".into()];
    row.detail.digest = "sha256:abc123".into();
    let room = Room {
        draw: crate::markdown::Draw::Full,
        width: 40,
        measure: |_| 1,
    };
    let rows: Vec<String> = whole(&row, "main", room)
        .into_iter()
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
    use crate::layout::Room;
    let room = Room {
        draw: crate::markdown::Draw::Full,
        width: 60,
        measure: |_| 1,
    };
    let rows: Vec<String> = whole(&query(false, true), "main", room)
        .into_iter()
        .map(|l| l.text)
        .collect();
    let text = rows.join("\n");
    assert!(
        text.contains("1. 1 ms") && text.contains("fast") && text.contains("3. 50 ms"),
        "{text}"
    );
}

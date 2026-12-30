//! Several requests: tabs, kept answers, Review and Submit, arrivals and
//! withdrawn requests.
use super::super::*;
use super::{Reader, plain, query, room};

fn open(reader: &Reader) -> Tab {
    reader.boxed.open
}

fn tab(id: u64) -> Tab {
    Tab::Request(RequestId(id))
}

#[test]
fn decision_box_head_shows_host_assigned_agent_address() {
    let line_text = |line: &crate::line::Line| -> String { line.runs().map(|(_, s)| s).collect() };
    let mut perm = plain(1);
    perm.address = "main/tester".into();
    let perm_painted =
        Box::new(&[perm.clone()], false).paint(&[perm], &|_| "fallback".into(), room(80));
    let perm_text = perm_painted
        .lines
        .iter()
        .map(line_text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(perm_text.contains("main/tester wants to"), "{perm_text}");

    let mut q = query(2, false, true);
    q.address = "main/tester".into();
    let q_painted = Box::new(&[q.clone()], false).paint(&[q], &|_| "fallback".into(), room(80));
    let q_text = q_painted
        .lines
        .iter()
        .map(line_text)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(q_text.contains("main/tester asks:"), "{q_text}");
}

#[test]
fn answers_are_kept_and_nothing_is_sent_before_submit() {
    let asks = [plain(1), plain(2), query(3, false, false)];
    let mut reader = Reader::new(&asks, false);
    assert!(reader.boxed.keeping);
    assert_eq!(reader.press(Key::Yes, &asks), []);
    assert_eq!(open(&reader), tab(2), "the next open one");
    assert_eq!(reader.press(Key::Enter, &asks), [], "No is kept");
    assert_eq!(open(&reader), tab(3));
    assert_eq!(reader.press(Key::Digit(2), &asks), []);
    assert_eq!(open(&reader), Tab::Review);
    let sent: Vec<(u64, Answer, bool)> = (reader.press(Key::Enter, &asks).into_iter())
        .map(|r| (r.request.0, r.answer, r.choice.is_some()))
        .collect();
    assert_eq!(
        sent,
        [
            (1, Answer::Once, false),
            (2, Answer::Refuse, false),
            (3, Answer::Refuse, true)
        ]
    );
    assert_eq!(reader.press(Key::Enter, &asks), [], "each once");
}

#[test]
fn a_request_with_no_answer_stays_and_the_box_begins_again_on_it() {
    let asks = [plain(1), plain(2)];
    let mut reader = Reader::new(&asks, false);
    reader.press(Key::Right, &asks);
    reader.press(Key::Yes, &asks);
    assert_eq!(open(&reader), tab(1), "round to the one not answered");
    reader.press(Key::Left, &asks);
    assert_eq!(open(&reader), Tab::Review);
    let sent = reader.press(Key::Enter, &asks);
    assert_eq!(sent.iter().map(|r| r.request.0).collect::<Vec<_>>(), [2]);
    let left = [plain(1)];
    reader.boxed.sync(&left);
    assert_eq!(open(&reader), tab(1));
    assert!(!reader.boxed.keeping, "one request: Enter sends again");
}

/// A question that opens by itself takes no key before it was drawn, and
/// counts as one of its own: `keyboard` then gives it no key at once.
#[test]
fn a_tab_that_opens_by_itself_takes_no_key_at_once() {
    let asks = [plain(1), plain(2)];
    let mut reader = Reader::new(&asks, false);
    let before = reader.boxed.opened();
    let _ = reader.boxed.key(Key::Yes, &asks);
    assert_eq!(open(&reader), tab(2));
    assert_eq!(reader.boxed.key(Key::Yes, &asks), [], "not drawn yet");
    assert!(reader.boxed.drafts.iter().any(|d| d.kept.is_none()));
    assert_eq!(reader.boxed.opened(), before + 1);
}

/// A tab an arrow opens for the first time is looked at before it answers.
#[test]
fn a_tab_an_arrow_opens_takes_an_answer_300_ms_after_its_frame() {
    let asks = [plain(1), plain(2)];
    let mut reader = Reader::new(&asks, false);
    let _ = reader.boxed.key(Key::Right, &asks);
    reader.boxed.laid(&asks, room(80));
    reader.boxed.tick(reader.now, true);
    reader.boxed.tick(reader.now + ARM_MS - 1, false);
    let _ = reader.boxed.key(Key::Yes, &asks);
    assert_eq!(open(&reader), tab(2), "still guarded");
    reader.boxed.tick(reader.now + ARM_MS, false);
    let _ = reader.boxed.key(Key::Yes, &asks);
    assert_eq!(open(&reader), tab(1), "kept, and back to the other");
}

/// A tab the operator opens is read before it takes a key.
#[test]
fn a_tab_opened_by_an_arrow_takes_no_key_before_it_is_drawn() {
    let asks = [plain(1), plain(2)];
    let mut reader = Reader::new(&asks, false);
    let _ = reader.boxed.key(Key::Right, &asks);
    assert_eq!(reader.boxed.key(Key::Yes, &asks), []);
    assert_eq!(
        reader
            .boxed
            .drafts
            .iter()
            .filter(|d| d.kept.is_some())
            .count(),
        0
    );
}

#[test]
fn an_arrival_adds_a_tab_and_leaves_focus_and_enter_as_they_were() {
    let one = [plain(1)];
    let mut reader = Reader::new(&one, false);
    let two = [plain(1), plain(2)];
    reader.boxed.sync(&two);
    reader.read(&two);
    assert_eq!(open(&reader), tab(1));
    assert!(reader.boxed.drafts.iter().any(|d| d.new));
    assert!(!reader.boxed.keeping);
    let sent = reader.press(Key::Enter, &two);
    assert_eq!(sent.len(), 1, "it opened with one: Enter sends");
    reader.boxed.sync(&[plain(2)]);
    assert_eq!(open(&reader), tab(2));
}

#[test]
fn a_withdrawn_request_loses_its_tab_and_its_kept_answer() {
    let asks = [plain(1), plain(2), plain(3)];
    let mut reader = Reader::new(&asks, false);
    reader.press(Key::Yes, &asks);
    let left = [plain(2), plain(3)];
    reader.boxed.sync(&left);
    reader.read(&left);
    assert_eq!(open(&reader), tab(2), "the open tab stays");
    let last = [plain(3)];
    reader.boxed.sync(&last);
    assert_eq!(open(&reader), tab(3));
    assert_eq!(reader.boxed.key(Key::Yes, &last), [], "guarded");
    reader.read(&last);
    reader.press(Key::Yes, &last);
    let sent = reader.press(Key::Enter, &last);
    assert_eq!(sent.iter().map(|r| r.request.0).collect::<Vec<_>>(), [3]);
}

#[test]
fn esc_on_review_goes_back_and_sends_nothing() {
    let asks = [plain(1), plain(2)];
    let mut reader = Reader::new(&asks, false);
    reader.press(Key::No, &asks);
    reader.press(Key::No, &asks);
    assert_eq!(open(&reader), Tab::Review);
    assert_eq!(reader.press(Key::Esc, &asks), []);
    assert_eq!(open(&reader), tab(1));
}

/// Review shows each command whole, and Submit waits until its last row
/// was on screen.
#[test]
fn a_review_taller_than_the_terminal_is_read_before_it_is_sent() {
    let asks = [plain(1), plain(2), plain(3), plain(4)];
    let mut reader = Reader::new(&asks, false);
    reader.boxed.height = Some(19);
    for _ in 0..4 {
        reader.press(Key::No, &asks);
    }
    assert_eq!(open(&reader), Tab::Review);
    assert_eq!(reader.press(Key::Enter, &asks), [], "rows below");
    let mut sent = Vec::new();
    for _ in 0..40 {
        reader.press(Key::Down, &asks);
    }
    reader.press(Key::Up, &asks);
    sent.extend(reader.press(Key::Enter, &asks));
    assert_eq!(sent.len(), 4);
    let painted = reader.boxed.paint(&asks, &|_| "main".into(), room(80));
    assert!(painted.lines.iter().any(|l| l.text.contains("rows ")));
}

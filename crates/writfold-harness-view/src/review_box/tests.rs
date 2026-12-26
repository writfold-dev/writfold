use super::*;

fn room(width: usize) -> Room {
    Room {
        draw: crate::markdown::Draw::Full,
        width,
        measure: |_| 1,
    }
}

fn review(lines: usize, post: bool) -> Review {
    let body: Vec<String> = (1..=lines).map(|n| format!("line {n}")).collect();
    Review {
        id: "3fa9c1d2".into(),
        question: "report: post this as a public issue on writfold-dev/writfold?".into(),
        title: "search: fewer rows\u{1b}[2J".into(),
        body: body.join("\n"),
        notes: vec![("sends".into(), "the title and text above".into())],
        post: post.then(|| "Yes, post this report".into()),
        ..Review::default()
    }
}

fn text(review: &mut Review, height: usize) -> String {
    let lines = review.paint(room(80), height).lines;
    let rows: Vec<String> = lines.iter().map(|line| line.text.clone()).collect();
    rows.join("\n")
}

#[test]
fn it_shows_every_line_and_starts_on_keeping() {
    let mut review = review(5, true);
    let shown = text(&mut review, 60);
    for n in 1..=5 {
        assert!(shown.contains(&format!("line {n}")), "{shown}");
    }
    assert!(shown.contains("❯ 2. No, keep the draft"), "{shown}");
    assert!(!shown.contains('\u{1b}'), "{shown}");
    assert_eq!(review.key(&Key::Enter), Some(Choice::Keep));
    assert_eq!(review.key(&Key::Esc), Some(Choice::Keep));
    assert_eq!(review.key(&Key::No), Some(Choice::Keep));
    assert_eq!(review.key(&Key::Char('n')), Some(Choice::Keep));
    assert_eq!(
        review.key(&Key::Char('y')),
        None,
        "y posts nothing by itself"
    );
    assert_eq!(review.key(&Key::Enter), Some(Choice::Post));
    assert_eq!(review.key(&Key::Digit(3)), None);
    assert_eq!(review.key(&Key::Enter), Some(Choice::Drop));
    assert_eq!(review.key(&Key::Digit(4)), None);
    assert_eq!(review.key(&Key::Enter), Some(Choice::Edit));
}

#[test]
fn posting_waits_for_the_last_line() {
    let mut review = review(30, true);
    let shown = text(&mut review, 22);
    assert!(
        shown.contains("line 6") && !shown.contains("line 7"),
        "{shown}"
    );
    assert!(shown.contains("rows 1-6 of 30"), "{shown}");
    review.key(&Key::Yes);
    assert_eq!(review.key(&Key::Enter), None, "not read to its end");
    // Up and down move between the answers and leave the rows (#1309).
    review.key(&Key::Down);
    review.key(&Key::Up);
    let shown = text(&mut review, 22);
    assert!(shown.contains("rows 1-6 of 30"), "{shown}");
    assert!(shown.contains("❯ 1. Yes"), "{shown}");
    for _ in 0..4 {
        review.key(&Key::PageDown);
        text(&mut review, 22);
    }
    assert_eq!(review.key(&Key::Enter), Some(Choice::Post));
    let shown = text(&mut review, 22);
    assert!(shown.contains("rows 25-30 of 30"), "{shown}");
}

#[test]
fn a_draft_that_cannot_be_posted_has_no_first_option() {
    let mut review = review(2, false);
    let shown = text(&mut review, 60);
    assert!(shown.contains("❯ 1. No, keep the draft"), "{shown}");
    assert!(!shown.contains("Yes"), "{shown}");
    assert_eq!(review.key(&Key::Yes), None);
    assert_eq!(review.key(&Key::Enter), Some(Choice::Keep));
}

#[test]
fn a_press_focuses_and_a_second_one_answers() {
    let mut review = review(2, true);
    text(&mut review, 60);
    assert_eq!(review.key(&Key::Click(2)), None);
    assert_eq!(review.key(&Key::Click(2)), Some(Choice::Drop));
}

#[test]
fn enter_after_text_meant_for_the_prompt_answers_nothing() {
    let mut strayed = review(3, true);
    strayed.stray();
    assert_eq!(strayed.key(&Key::Enter), None);
    let mut typed = review(3, true);
    typed.key(&Key::Char('w'));
    assert_eq!(typed.key(&Key::Enter), None);
    assert!(text(&mut typed, 40).contains("typing does not answer"));
    typed.key(&Key::Down);
    assert!(typed.key(&Key::Enter).is_some());
    assert_eq!(strayed.key(&Key::Esc), Some(Choice::Keep));
}

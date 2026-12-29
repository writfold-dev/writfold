//! A grant (#956): the box for the host's question about a folder.
use super::*;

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
        claim: false,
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

/// What the box says of an outside call is true of it (#1295): a plain
/// command can be answered for, any other line is asked every time.
#[test]
fn the_outside_box_says_how_often_it_asks_and_what_would_do_instead() {
    let shown = |argv| {
        let mut row = super::ask(1, "git -C /d worktree add ../x", argv);
        row.detail.rung = "no sandbox".into();
        row.detail.instead = "use the worktree tool".into();
        let lines = crate::decide::facts::lines(&row, super::room(100), crate::line::Tone::Faint);
        lines
            .iter()
            .map(|line| line.text.clone())
            .collect::<Vec<_>>()
    };
    let plain = shown(Some(&["make", "all"][..]));
    assert!(
        plain.contains(
            &"│  SCOPE    asked each time, unless you answer for this exact command".into()
        )
    );
    assert!(
        plain.contains(&"│  INSTEAD  use the worktree tool".into()),
        "{plain:?}"
    );
    let line = shown(None);
    assert!(
        line.contains(&"│  SCOPE    asked every time".into()),
        "{line:?}"
    );
}

/// #1339: a site is kept only from session words. A box without them, as a
/// lent one is (#1413), has no row that keeps it, and its yes keeps nothing.
#[test]
fn only_a_box_with_session_words_keeps_a_site() {
    let sent = |words: Option<&[&str]>| {
        let mut row = super::ask(1, "https://example.org/a", words);
        row.tool = "web".into();
        let asks = [row];
        let mut reader = super::Reader::new(&asks, false);
        let keys = [Key::Digit(5), Key::Yes];
        let replies = keys.iter().flat_map(|key| reader.press(key.clone(), &asks));
        let sent: Vec<_> = replies.map(|r| (r.answer, r.folders)).collect();
        (asks[0].site().map(str::to_owned), sent)
    };
    let (site, got) = sent(Some(&["\u{0}web", "https://example.org"]));
    assert_eq!(site.as_deref(), Some("https://example.org"));
    assert_eq!(got, [(Answer::Session, true)]);
    assert_eq!(sent(None), (None, vec![(Answer::Once, false)]));
}

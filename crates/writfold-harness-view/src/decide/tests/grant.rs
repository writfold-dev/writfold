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

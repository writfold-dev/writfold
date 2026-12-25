//! The command menu's keys on the input thread.
use super::*;
use writfold_harness_view::list;

fn menu_keys(inputs: &[Input]) -> Vec<writfold_harness_view::slash::Key> {
    inputs
        .iter()
        .filter_map(|input| match input {
            Input::Menu(key) => Some(*key),
            _ => None,
        })
        .collect()
}

#[test]
fn a_leading_slash_gives_the_arrows_enter_and_esc_to_the_command_menu() {
    use writfold_harness_view::slash::Key as Slash;
    let mut reader = Reader::default();
    // Ordinary text is untouched: Esc interrupts, Enter submits.
    typed(&mut reader, "fix it");
    assert!(menu_keys(&reader.read(key(KeyCode::Down))).is_empty());
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Interrupt]);
    reader.read(ctrl_key('c'));
    // A slash opens the menu: the arrows and Esc are its.
    typed(&mut reader, "/");
    assert_eq!(
        menu_keys(&reader.read(key(KeyCode::Down))),
        [Slash::List(list::Key::Down)]
    );
    assert_eq!(
        menu_keys(&reader.read(key(KeyCode::Up))),
        [Slash::List(list::Key::Up)]
    );
    assert_eq!(menu_keys(&reader.read(key(KeyCode::Esc))), [Slash::Esc]);
    // Esc closed it: the text stays and Enter sends it as it stands.
    let sent = reader.read(key(KeyCode::Enter));
    assert!(sent.contains(&Input::Submit("/".into())), "{sent:?}");
    // Typing again opens it; Enter runs the menu's choice and clears the prompt.
    typed(&mut reader, "/appr");
    let run = reader.read(key(KeyCode::Enter));
    assert_eq!(menu_keys(&run), [Slash::List(list::Key::Enter)]);
    assert!(
        run.contains(&Input::Draft {
            text: String::new(),
            cursor: 0,
            pastes: Default::default(),
        }),
        "{run:?}"
    );
}

#[test]
fn the_menu_takes_down_before_the_agent_picker_does() {
    use writfold_harness_view::slash::Key as Slash;
    let reader = Reader::default();
    reader.shared.set_rows(true);
    let mut reader = reader;
    typed(&mut reader, "/");
    let moved = reader.read(key(KeyCode::Down));
    assert_eq!(menu_keys(&moved), [Slash::List(list::Key::Down)]);
    assert!(
        !moved.iter().any(|input| matches!(input, Input::Pick(_))),
        "{moved:?}"
    );
}

#[test]
fn a_slash_inside_a_line_or_a_second_line_is_not_a_command() {
    let mut reader = Reader::default();
    typed(&mut reader, "see /usr/bin");
    assert!(menu_keys(&reader.read(key(KeyCode::Down))).is_empty());
    reader.read(ctrl_key('c'));
    typed(&mut reader, "/a");
    reader.read(Key::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)));
    assert!(menu_keys(&reader.read(key(KeyCode::Down))).is_empty());
}

/// A first word that is a path is no command: the keys are the editor's,
/// and Enter sends it as a prompt that Up brings back.
#[test]
fn a_path_as_the_first_word_is_a_prompt() {
    let mut reader = Reader::default();
    typed(&mut reader, "/home/u/x.rs fails");
    assert!(menu_keys(&reader.read(key(KeyCode::Tab))).is_empty());
    let sent = reader.read(key(KeyCode::Enter));
    assert!(
        sent.contains(&Input::Submit("/home/u/x.rs fails".into())),
        "{sent:?}"
    );
}

/// The loop opened the pager (`/help`): the next key is the pager's.
#[test]
fn a_pager_the_loop_opened_has_the_next_key() {
    let mut reader = Reader::default();
    reader.shared.paged();
    assert_eq!(
        reader.read(key(KeyCode::Char('j'))),
        vec![Input::Page(Page::Down)]
    );
    assert_eq!(
        reader.read(key(KeyCode::Char('q'))),
        vec![Input::Page(Page::Close)]
    );
    typed(&mut reader, "j");
}

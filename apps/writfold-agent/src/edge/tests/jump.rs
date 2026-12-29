//! Ctrl+T opens a running child (#454).
use super::*;

#[test]
fn ctrl_t_opens_a_child_from_the_prompt_only_while_rows_are_shown() {
    use writfold_harness_view::picker::Key as Pick;
    let mut reader = TestReader::default();
    assert!(matches!(
        &reader.read(ctrl_key('t'))[..],
        [Input::Draft { .. }]
    ));
    reader.local.rows = true;
    assert_eq!(reader.read(ctrl_key('t')), vec![Input::Pick(Pick::Jump)]);
    assert_eq!(reader.read(ctrl_key('t')), vec![Input::Pick(Pick::Jump)]);
    assert_eq!(reader.read(key(KeyCode::Esc)), vec![Input::Pick(Pick::Esc)]);
}

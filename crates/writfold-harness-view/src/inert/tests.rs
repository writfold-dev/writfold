use super::*;

/// Every character a terminal acts on, and every one this names besides.
fn all() -> impl Iterator<Item = char> {
    (0..=0x10_FFFF_u32)
        .filter_map(char::from_u32)
        .filter(|&c| unseen(None, c, None))
}

#[test]
fn every_such_character_is_named_and_the_name_holds_none() {
    let mut seen = 0;
    for c in all() {
        let drawn = shown(&format!("a{c}b"), "    ", &[]);
        assert!(!drawn.text.contains(acts), "{:x}", u32::from(c));
        assert_eq!(drawn.text, format!("a{}b", named(c)));
        assert_eq!(drawn.named, [(1, drawn.text.len() - 1)]);
        seen += 1;
    }
    // C0 but tab and line feed, DEL, C1, the direction controls and the tags.
    assert!(seen > 30 + 1 + 32 + 12 + 128, "{seen}");
    for c in [
        '\u{1b}',
        '\u{9b}',
        '\u{202e}',
        '\u{2066}',
        '\u{e0041}',
        '\u{200b}',
        '\r',
    ] {
        assert_eq!(counted(&c.to_string()), 1, "{:x}", u32::from(c));
    }
}

#[test]
fn a_joiner_at_work_is_left_and_a_loose_one_is_named() {
    assert_eq!(shown("👩\u{200d}💻", "", &[]).text, "👩\u{200d}💻");
    assert_eq!(shown("می\u{200c}شود", "", &[]).text, "می\u{200c}شود");
    assert_eq!(shown("a\u{200d}b", "", &[]).text, "a\\u{200d}b");
    assert_eq!(counted("é\ta\n界"), 0);
}

#[test]
fn places_move_with_what_is_drawn() {
    let text = "a\t\u{1b}b\nc";
    let drawn = shown(text, "____", &[text.len(), 0, 2, 3]);
    assert_eq!(drawn.text, "a____\\x1bb\nc");
    assert_eq!(drawn.at, [drawn.text.len(), 0, 5, 9]);
}

#[test]
fn the_net_leaves_no_row_a_terminal_acts_on() {
    assert_eq!(net("a\u{1b}]0;t\u{7}"), "a\u{fffd}]0;t\u{fffd}");
    assert!(matches!(net("plain"), Cow::Borrowed(_)));
}

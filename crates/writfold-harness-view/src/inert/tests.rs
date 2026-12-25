use super::*;

/// Every character a terminal acts on, and every one this names besides.
fn all() -> impl Iterator<Item = char> {
    (0..=0x10_FFFF_u32)
        .filter_map(char::from_u32)
        .filter(|&c| unseen(Rule::Prompt, None, c, None))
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
        assert!(counted(&c.to_string()).any(), "{:x}", u32::from(c));
    }
}

#[test]
fn a_joiner_at_work_is_left_and_a_loose_one_is_named() {
    assert_eq!(shown("👩\u{200d}💻", "", &[]).text, "👩\u{200d}💻");
    assert_eq!(shown("می\u{200c}شود", "", &[]).text, "می\u{200c}شود");
    assert_eq!(shown("a\u{200d}b", "", &[]).text, "a\\u{200d}b");
    assert!(!counted("é\ta\n界").any());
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

/// Exactly one joiner between two signs is at work; beside another joiner, a
/// space, punctuation or a named character it is named. A command names
/// every one.
#[test]
fn only_a_joiner_at_work_is_left_and_only_in_a_prompt() {
    let prompt = |text: &str| written(Rule::Prompt, text);
    assert_eq!(
        prompt("👩\u{200d}❤\u{fe0f}\u{200d}👨"),
        "👩\u{200d}❤\u{fe0f}\u{200d}👨"
    );
    for loose in [
        "é\u{200d}\u{200d}é",
        "é\u{200c}\u{200d}é",
        "é\u{200d} é",
        "é\u{200d}。",
        "“\u{200d}é",
        "é\u{200d}\u{202e}é",
        "é\u{200d}\u{200b}é",
        "é\u{200d}",
        "\u{200d}é",
    ] {
        assert!(
            prompt(loose).contains("\\u{200"),
            "{loose:?}: {}",
            prompt(loose)
        );
        assert!(
            prompt(loose).contains("200d"),
            "{loose:?}: {}",
            prompt(loose)
        );
    }
    let command = written(Rule::Whole, "👩\u{200d}💻");
    assert_eq!(command, "👩\\u{200d}💻");
}

/// What is not the operator's to check before it runs is left as the
/// terminal has it, but for what a terminal would act on.
#[test]
fn passing_text_keeps_its_harmless_invisibles() {
    let text = "co\u{ad}op\u{feff} 👩\u{200d}💻 a\u{200b}b\u{fe0f}";
    assert_eq!(written(Rule::Passing, text), text);
    assert_eq!(written(Rule::Passing, "a\u{202e}\u{1b}"), "a\\u{202e}\\x1b");
}

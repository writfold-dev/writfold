//! A paste is kept as it came (#1461): the draft's text is the text before
//! the cursor, the paste with its line ends made line feeds, and the text
//! after it.
use super::*;

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// The paste into a draft of `before` and `after`, the cursor between them.
fn pasted(before: &str, paste: &str, after: &str) -> Result<Draft, Refused> {
    let mut draft = Draft::default();
    draft.insert(before)?;
    let at = draft.cursor;
    draft.insert(after)?;
    draft.cursor = at;
    draft.insert(paste)?;
    Ok(draft)
}

fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

#[test]
fn every_control_character_and_line_end_is_kept() -> Result<(), Refused> {
    let every = (1..=0x9f_u32)
        .chain([0x61c, 0x200b, 0x200e, 0x200f])
        .chain(0x202a..=0x202e)
        .chain(0x2066..=0x2069)
        .chain(0xe0000..=0xe007f)
        .filter_map(char::from_u32);
    for c in every {
        let paste = format!("a{c}b");
        let draft = pasted("x ", &paste, " y")?;
        assert_eq!(
            draft.text,
            format!("x {} y", lines(&paste)),
            "{:x}",
            u32::from(c)
        );
        assert_eq!(draft.before(), format!("x {}", lines(&paste)));
    }
    let draft = pasted("", "one\r\ntwo\rthree\nfour\t\x1b[31m\r\n", "")?;
    assert_eq!(draft.text, "one\ntwo\nthree\nfour\t\x1b[31m\n");
    Ok(())
}

#[test]
fn a_seeded_run_of_texts_goes_in_exactly() -> Result<(), Refused> {
    const PIECES: [&str; 14] = [
        "a",
        " ",
        "\t",
        "\r",
        "\n",
        "\r\n",
        "\x1b[0m",
        "\u{9b}",
        "\u{202e}",
        "界",
        "é",
        "\u{e0041}",
        "`",
        "\u{200d}",
    ];
    let mut rng = Rng(1461);
    for case in 0..2000 {
        let text = |rng: &mut Rng| -> String {
            (0..rng.below(20))
                .map(|_| PIECES[rng.below(PIECES.len())])
                .collect()
        };
        let (before, paste, after) = (text(&mut rng), text(&mut rng), text(&mut rng));
        let draft = pasted(&before, &paste, &after)?;
        let want = [lines(&before), lines(&paste), lines(&after)].concat();
        assert_eq!(draft.text, want, "case {case}");
    }
    Ok(())
}

/// What a key typed around the words is left off what is sent; what a paste
/// brought is not.
#[test]
fn a_pasted_indent_and_last_line_end_are_sent() {
    let mut draft = Draft::default();
    let paste = "\tcargo test\n";
    assert_eq!(draft.insert(paste), Ok(Unseen::default()));
    assert_eq!(draft.sent(), (paste, 0));
    let mut draft = Draft::default();
    let typed = |draft: &mut Draft, text: &str| assert!(draft.put(text, false));
    typed(&mut draft, "  why");
    assert_eq!(draft.insert(" \tfails\n"), Ok(Unseen::default()));
    typed(&mut draft, "  ");
    assert_eq!(draft.sent(), ("why \tfails\n", 2));
}

/// Two messages taken back that do not fit together both come back.
#[test]
fn what_is_brought_back_is_never_dropped() {
    let mut draft = Draft::default();
    let two = format!("{}\n\n{}", "a".repeat(MOST - 10), "b".repeat(100));
    draft.bring_back(&two);
    assert_eq!(draft.text(), two);
    assert_eq!(draft.over(), Some(two.len()));
    draft.clear();
    draft.bring_back("short");
    assert_eq!(draft.over(), None);
}

#[test]
fn leading_utf8_bom_is_stripped_on_paste_and_submit() {
    let mut draft = Draft::default();
    assert_eq!(draft.insert("\u{FEFF}/work /tmp/a"), Ok(Unseen::default()));
    assert_eq!(draft.text(), "/work /tmp/a");
    assert_eq!(draft.sent(), ("/work /tmp/a", 0));

    let mut draft = Draft::default();
    assert!(draft.paste("\u{FEFF}\u{FEFF}/find hello").is_ok());
    assert_eq!(draft.text(), "/find hello");
    assert_eq!(
        writfold_harness_view::slash::parse(draft.sent().0),
        Ok(writfold_harness_view::slash::Command::Find("hello".into()))
    );

    // Embedded BOM inside text is preserved and still counted as invisible.
    let mut draft = Draft::default();
    let unseen = draft.insert("a\u{FEFF}b").unwrap_or_default();
    assert_eq!(draft.text(), "a\u{FEFF}b");
    assert_eq!(unseen.invisible, 1);
}

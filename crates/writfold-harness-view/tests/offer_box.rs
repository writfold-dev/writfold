//! The box of the first start, at 80 and 60 columns and in ASCII.
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::{
    decide::Key,
    offer_box::{Choice, Offer},
};

fn offer() -> Offer {
    let store =
        "~/.local/share/store/ab12cd34ef567890ab12cd34ef567890ab12cd34ef567890ab12cd34ef567890";
    Offer {
        programs: vec![(
            "cargo, gh, rg, rustc, rustfmt".into(),
            "~/.local/bin".into(),
        )],
        folders: vec![
            "~/.local/bin".into(),
            format!("{store}/bin"),
            format!("{store}/lib"),
            "~/.cargo/registry/index".into(),
            "~/.cargo/registry/cache".into(),
        ],
        already: 2,
        also: Some(
            "cargo finds its downloaded packages. Your cargo tokens and settings stay hidden."
                .into(),
        ),
        left_out: vec![
            "~/tools/lib, which may hold a sign-in. Programs in ~/tools/bin may not start.".into(),
        ],
        ..Offer::default()
    }
}

fn text(offer: &mut Offer, width: usize, height: usize) -> String {
    let room = Room {
        draw: Draw::Full,
        width,
        measure: |_| 1,
    };
    let lines = offer.paint(room, height).lines;
    assert!(
        lines.iter().all(|line| line.text.chars().count() <= width),
        "a row is wider than {width}"
    );
    let rows: Vec<&str> = lines.iter().map(|line| line.text.trim_end()).collect();
    format!("{}\n", rows.join("\n"))
}

/// The golden file, written anew with `BLESS=1`.
fn golden(name: &str, got: &str) -> Result<(), std::io::Error> {
    let file = format!(
        "{}/tests/golden_offer/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(&file, got)?;
    }
    assert_eq!(std::fs::read_to_string(&file)?, got, "{name}");
    Ok(())
}

#[test]
fn the_box_at_80_and_60_columns_and_in_ascii() -> Result<(), std::io::Error> {
    golden("80", &text(&mut offer(), 80, 60))?;
    golden("60", &text(&mut offer(), 60, 60))?;
    let ascii = writfold_harness_view::glyph::plain_text(&text(&mut offer(), 80, 60));
    golden("80-ascii", &ascii)
}

#[test]
fn it_starts_on_no_and_yes_waits_for_the_last_folder() {
    let mut offer = offer();
    let shown = text(&mut offer, 80, 18);
    assert!(shown.contains("❯ 2. No, show nothing"), "{shown}");
    assert!(shown.contains("before you can say yes"), "{shown}");
    assert_eq!(offer.key(&Key::Enter), Some(Choice::No));
    assert_eq!(offer.key(&Key::Esc), Some(Choice::Later));
    assert_eq!(offer.key(&Key::Char('y')), None, "y answers nothing alone");
    assert_eq!(offer.key(&Key::Enter), None, "not all of it was seen");
    for _ in 0..40 {
        if text(&mut offer, 80, 18).contains("to undo") {
            break;
        }
        offer.key(&Key::PageDown);
    }
    // Up moves to Yes, however far the rows were read (#1309).
    offer.key(&Key::Up);
    assert_eq!(offer.key(&Key::Enter), Some(Choice::Yes));
    assert_eq!(offer.key(&Key::Char('n')), None, "n answers nothing alone");
    assert_eq!(offer.key(&Key::Enter), Some(Choice::No));
}

#[test]
fn a_prompt_typed_into_the_box_answers_nothing() {
    for typed in ["okay", "say yes", "fix issue 12", "why"] {
        let mut offer = offer();
        text(&mut offer, 80, 60);
        for c in typed.chars() {
            let key = c.to_digit(10).and_then(|n| u8::try_from(n).ok());
            let key = key.map_or(Key::Char(c), Key::Digit);
            assert_eq!(offer.key(&key), None, "{typed}");
        }
        assert_eq!(offer.key(&Key::Enter), None, "{typed}");
        assert!(text(&mut offer, 80, 60).contains("typing does not answer"));
        offer.key(&Key::Up);
        assert_eq!(offer.key(&Key::Enter), Some(Choice::Yes), "{typed}");
    }
}

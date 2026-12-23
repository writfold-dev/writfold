//! The report draft's box (#890) as rows, at 100 and 60 columns and in
//! ASCII. `BLESS=1` writes the frames.
use std::path::PathBuf;
use writfold_harness_view::{
    layout::Room,
    markdown::Draw,
    review_box::Review,
    tape::{ascii_cells, cells, render_lines},
};

fn review() -> Review {
    let body = "about: search\nkind: bug\nversion: writfold 0.6.0 · writfold-agent · gpt-6.3-astra · linux x86_64\nfingerprint: 3fa9c1d2e07b44aa\nseen: 2 times\n\n### Expected\n\n```text\nThe receipt said `complete · 14 rows`, so 14 rows.\n```\n\n### Got\n\n```text\n9 rows under the receipt `complete · 14 rows`.\n```\n\nReplaced before posting: path 2.\n\nA person read this report before it was posted.\n";
    Review {
        id: "3fa9c1d2e07b44aa".into(),
        question: "report: post this as a public issue on writfold-dev/writfold?".into(),
        title: "search: a second call returns fewer rows than its receipt says".into(),
        body: body.into(),
        notes: [
            (
                "sends",
                "the title and the text above and nothing else, as you, through gh",
            ),
            (
                "first",
                "the tracker is searched for the fingerprint; a match is not posted again",
            ),
            ("without it", "the draft stays on this machine"),
        ]
        .map(|(name, says)| (name.to_owned(), says.to_owned()))
        .into(),
        post: Some("Yes, post this report".into()),
        ..Review::default()
    }
}

#[test]
fn the_box_matches_its_golden_frames() -> Result<(), Box<dyn std::error::Error>> {
    let mut got = String::new();
    for (width, ascii) in [(100, false), (59, false), (100, true)] {
        let room = Room {
            draw: if ascii { Draw::Marks } else { Draw::Full },
            width,
            measure: if ascii { ascii_cells } else { cells },
        };
        let title = format!("{width}{}", if ascii { " ascii" } else { "" });
        got.push_str(&render_lines(
            &title,
            &review().paint(room, 60).lines,
            ascii,
        ));
    }
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_review/report_box.txt");
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(&file, &got)?;
        return Ok(());
    }
    let wanted = std::fs::read_to_string(&file)?;
    assert!(
        wanted == got,
        "the box changed\n--- wanted\n{wanted}\n--- got\n{got}"
    );
    Ok(())
}

//! The report draft's box and result blocks (#890) as rows, at 100 and 60 columns and in
//! ASCII. `BLESS=1` writes the frames.
use std::path::PathBuf;
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::{
    line::Line,
    review_box::Review,
    scene::Scene,
    tape::{ascii_cells, cells, render_lines},
    transcript::transcript,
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
                "the title and the text above and nothing else, as you, through gh, outside the sandbox with the network",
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

fn golden(name: &str, lines: impl Fn(Room) -> Vec<Line>) -> Result<(), Box<dyn std::error::Error>> {
    let mut got = String::new();
    for (width, ascii) in [(100, false), (59, false), (100, true)] {
        let room = Room {
            draw: if ascii { Draw::Marks } else { Draw::Full },
            width,
            measure: if ascii { ascii_cells } else { cells },
        };
        let title = format!("{width}{}", if ascii { " ascii" } else { "" });
        got.push_str(&render_lines(&title, &lines(room), ascii));
    }
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden_review")
        .join(format!("{name}.txt"));
    if std::env::var_os("BLESS").is_some() {
        std::fs::write(&file, &got)?;
        return Ok(());
    }
    let wanted = std::fs::read_to_string(&file)?;
    assert!(
        wanted == got,
        "{name} changed\n--- wanted\n{wanted}\n--- got\n{got}"
    );
    Ok(())
}

#[test]
fn the_box_matches_its_golden_frames() -> Result<(), Box<dyn std::error::Error>> {
    golden("report_box", |room| review().paint(room, 60, true).lines)
}

/// The blocks a send ends in: posted, and already on the tracker.
fn results() -> Scene {
    let at = "https://github.com/writfold-dev/writfold/issues";
    let mut scene = Scene::default();
    let posted = [
        "search: a second call returns fewer rows than its receipt says".to_owned(),
        format!("{at}/1204"),
        "complete \u{b7} posted by gh as you \u{b7} approved once by you".to_owned(),
    ];
    scene.reported("Report(sent 3fa9c1d2e07b44aa)", &posted);
    let known = [
        format!("already on the tracker, with the same fingerprint: {at}/1187"),
        "complete \u{b7} nothing was posted \u{b7} the draft is marked with the issue".to_owned(),
    ];
    scene.reported("Report(not sent 55aa90c1d2e3f405)", &known);
    scene
}

#[test]
fn what_a_send_came_to_matches_its_golden_frames() -> Result<(), Box<dyn std::error::Error>> {
    golden("report_results", |room| transcript(&results(), room, None))
}

/// `held` (#892): the block of a post no one read, the line of a draft that
/// waits, and the box of one with a hit on the deny list.
fn held() -> Scene {
    let mut scene = Scene::default();
    let posted = [
        "search: a second call returns fewer rows than its receipt says",
        "about: search",
        "kind: bug",
        "",
        "9 rows under the receipt `complete · 14 rows`.",
        "",
        "No person read this report before it was posted.",
        "https://github.com/writfold-dev/writfold/issues/1204",
        "complete \u{b7} posted by gh as you \u{b7} held by your file",
    ]
    .map(str::to_owned);
    scene.reported("Report(sent 3fa9c1d2e07b44aa)", &posted);
    let waits = [
        "your deny list has a hit, so it waits for you: /reports 55aa90c1d2e3f405",
        "complete \u{b7} nothing was posted",
    ]
    .map(str::to_owned);
    scene.reported("Report(not sent 55aa90c1d2e3f405)", &waits);
    scene
}

#[test]
fn what_held_does_matches_its_golden_frames() -> Result<(), Box<dyn std::error::Error>> {
    golden("report_held", |room| transcript(&held(), room, None))?;
    golden("report_hit", |room| hit().paint(room, 60, true).lines)
}

/// The box of a draft with a hit on the deny list: no option posts it.
fn hit() -> Review {
    let mut hit = review();
    hit.post = None;
    hit.notes = vec![
        ("deny list".to_owned(), "line 3: rule codename".to_owned()),
        (
            "without it".to_owned(),
            "the draft stays on this machine".to_owned(),
        ),
    ];
    hit
}

//! Tests for the `merge · change:N, proposed by a script` confirmation box (#1865).
use super::*;
use writfold_harness::detail::ProposalDetail;

fn proposal_ask(id: u64, files: usize) -> AskRow {
    let mut row = ask(id, "change:7", None);
    row.tool = "merge".into();
    row.detail.rung = "a proposed change".into();
    row.detail.digest = format!("sha256:prop-{id}");
    row.detail.change = vec![
        "--- a/crates/a.rs".into(),
        "+++ b/crates/a.rs".into(),
        "- parse_header(x)".into(),
        "+ read_header(x)".into(),
    ];
    row.detail.work_meta.proposal = Some(ProposalDetail {
        id: "change:7".into(),
        why: Some("rename parse_header to read_header".into()),
        looks: 15,
        total_places: files + 9,
        files: (0..files)
            .map(|i| (format!("crates/file_{i}.rs"), if i == 0 { 3 } else { 1 }))
            .collect(),
    });
    row
}

fn rendered(boxed: &Box, asks: &[AskRow], width: usize) -> String {
    boxed
        .paint(asks, &|_| "main".into(), room(width))
        .lines
        .into_iter()
        .map(|l| l.text)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn proposal_box_shows_summary_toggles_diff_and_answers_yes_or_no() {
    let asks = [proposal_ask(1, 14)];
    let mut reader = Reader::new(&asks, false);
    let summary = rendered(&reader.boxed, &asks, 80);
    assert!(
        summary.contains(
            "merge · change:7, proposed by a script · rename parse_header to read_header"
        ),
        "{summary}"
    );
    assert!(
        summary.contains("The script looked 15 times and changed nothing."),
        "{summary}"
    );
    assert!(summary.contains("14 files, 23 places"), "{summary}");
    assert!(summary.contains("crates/file_0.rs   3 places"), "{summary}");
    assert!(summary.contains("... 12 more"), "{summary}");
    assert!(
        summary
            .contains("Refused whole if one of these files, or a file the script read, has moved."),
        "{summary}"
    );
    assert!(summary.contains("d  the diff"), "{summary}");
    assert!(!summary.contains("- parse_header(x)"), "{summary}");

    // Press `d` -> toggles to full diff without incrementing dropped letters.
    assert_eq!(reader.press(Key::Char('d'), &asks), []);
    let diff = rendered(&reader.boxed, &asks, 80);
    assert!(diff.contains("- parse_header(x)"), "{diff}");
    assert!(diff.contains("+ read_header(x)"), "{diff}");
    assert!(diff.contains("d  summary"), "{diff}");
    assert!(!diff.contains("dropped"), "{diff}");

    // Press `d` again -> back to summary; `y` takes it.
    assert_eq!(reader.press(Key::Char('d'), &asks), []);
    assert!(rendered(&reader.boxed, &asks, 80).contains("14 files, 23 places"));
    let replies = reader.press(Key::Yes, &asks);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].answer, Answer::Once);

    // Narrow 60-col and ASCII rendering pass `assert_frame`.
    for width in [60, 80, 100] {
        let _ = reader.boxed.paint(&asks, &|_| "main".into(), room(width));
        let marks = crate::cells::Room {
            draw: crate::cells::Draw::Marks,
            width,
            measure: |_| 1,
        };
        let _ = reader.boxed.paint(&asks, &|_| "main".into(), marks);
    }

    // `n` leaves it.
    let mut reader_no = Reader::new(&asks, false);
    let replies_no = reader_no.press(Key::No, &asks);
    assert_eq!(replies_no.len(), 1);
    assert_eq!(replies_no[0].answer, Answer::Refuse);
}

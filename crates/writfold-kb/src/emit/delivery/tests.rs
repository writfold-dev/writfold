use super::{Answer, Page, Row, account};
use crate::emit::More;
use writfold_core::conflict::Finding;

fn decision(id: &str, notices: &[Finding]) -> Row {
    let mut row = Row {
        id: id.to_owned(),
        path: Some(format!("{id}.md")),
        disputes: notices.to_vec(),
        more: vec![More {
            label: "acceptance",
            ..More::default()
        }],
        ..Row::default()
    };
    for n in 0..notices.len() {
        row.more.push(More {
            label: "conflict",
            path: Some(format!("{id}-{n}.json")),
            ..More::default()
        });
    }
    row
}

#[test]
fn page_and_detail_omissions_are_additive_and_do_not_modify_the_answer() {
    let answer = Answer {
        rows: vec![
            decision("first", &[Finding::Inferred]),
            decision("second", &[Finding::Declared, Finding::Unknown]),
        ],
        counts: vec![
            ("conflict_omitted", 1),
            ("conflicts", 1),
            ("evidence_omitted", 4),
        ],
        ..Answer::default()
    };
    for (from, to, omitted, source) in [(0, 1, 3, "second-0.json"), (1, 2, 2, "first-0.json")] {
        let page = Page {
            from,
            to,
            needs: None,
            cursor: None,
        };
        let delivered = account(&answer, &page);
        assert!(delivered.partial);
        assert_eq!(
            &*delivered.counts,
            &[
                ("conflict_omitted", omitted),
                ("conflicts", 1),
                ("evidence_omitted", 4)
            ]
        );
        assert!(matches!(&*delivered.notes, [note] if note.contains(source)));
    }
    let full = account(
        &answer,
        &Page {
            from: 0,
            to: 2,
            needs: None,
            cursor: None,
        },
    );
    assert_eq!(&*full.counts, &answer.counts);
    assert!(full.notes.is_empty());
}

#[test]
fn no_fit_names_both_the_immediate_blocker_and_the_first_lost_notice() {
    let mut answer = Answer {
        rows: vec![decision("one", &[]), decision("two", &[Finding::Inferred])],
        ..Answer::default()
    };
    let page = Page {
        from: 0,
        to: 0,
        needs: Some(42),
        cursor: None,
    };
    let none = account(&answer, &page);
    assert!(none.partial);
    assert!(
        matches!(&*none.notes, [note] if note.contains("one.md") && note.contains("two-0.json"))
    );
    answer.rows = vec![decision(&"untrusted\n".repeat(1000), &[])];
    let none = account(&answer, &page);
    assert!(!none.partial);
    assert!(
        matches!(&*none.notes, [note] if note.contains("truncated") && !note.contains('\n') && note.len() < 1024)
    );
}

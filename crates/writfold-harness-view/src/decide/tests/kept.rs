//! Kept-folder checkbox under "Wider than this call" (#1314).
use super::*;
use writfold_harness::detail::WorkMeta;

fn folder_ask(keepable: bool, work: bool) -> AskRow {
    let mut row = plain(1);
    row.argv = None;
    row.detail.rung = "outside the work tree".into();
    if work {
        row.detail.work = vec!["/w/b-topic".into()];
    } else {
        row.detail.offered = vec!["/ref/docs".into()];
    }
    row.detail.work_meta = WorkMeta {
        repos: 0,
        own_kept: false,
        keepable,
        ..WorkMeta::default()
    };
    row
}

fn rendered(reader: &mut Reader, asks: &[AskRow]) -> String {
    reader
        .boxed
        .paint(asks, &|_| "main".into(), room(80))
        .lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn keep_folders_checkbox_only_offered_when_keepable_and_sent_only_with_yes_and_session() {
    for work in [false, true] {
        let asks = [folder_ask(true, work)];
        let mut reader = Reader::new(&asks, false);
        let text = rendered(&mut reader, &asks);
        assert!(
            text.contains("Keep for sessions started in this folder"),
            "checkbox missing for work={work}:\n{text}"
        );

        // Press Yes with default ticks -> folders=false, keep_folders=false.
        let mut once = reader.press(Key::Yes, &asks);
        if once.is_empty() {
            once = reader.press(Key::Enter, &asks);
        }
        assert_eq!(once.len(), 1);
        assert_eq!(once[0].answer, Answer::Once);
        assert!(!once[0].folders && !once[0].keep_folders);

        // Tick KeepFolders (option 5) -> automatically ticks Folders too; Yes sends both.
        let mut reader = Reader::new(&asks, false);
        assert!(reader.press(Key::Digit(5), &asks).is_empty());
        let mut replies = reader.press(Key::Yes, &asks);
        if replies.is_empty() {
            replies = reader.press(Key::Enter, &asks);
        }
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0].answer, Answer::Once);
        assert!(replies[0].folders && replies[0].keep_folders);

        // Tick KeepFolders then untick Folders (option 4) -> unticks KeepFolders too.
        let mut reader = Reader::new(&asks, false);
        assert!(reader.press(Key::Digit(5), &asks).is_empty());
        assert!(reader.press(Key::Digit(4), &asks).is_empty());
        let mut replies = reader.press(Key::Yes, &asks);
        if replies.is_empty() {
            replies = reader.press(Key::Enter, &asks);
        }
        assert_eq!(replies.len(), 1);
        assert!(!replies[0].folders && !replies[0].keep_folders);

        // Tick KeepFolders then answer No -> never keeps.
        let mut reader = Reader::new(&asks, false);
        assert!(reader.press(Key::Digit(5), &asks).is_empty());
        let mut replies = reader.press(Key::No, &asks);
        if replies.is_empty() {
            replies = reader.press(Key::Enter, &asks);
        }
        assert_eq!(replies.len(), 1);
        assert_eq!(replies[0].answer, Answer::Refuse);
        assert!(!replies[0].keep_folders);
    }
}

#[test]
fn unkeepable_folder_never_offers_keep_checkbox() {
    let asks = [folder_ask(false, true)];
    let mut reader = Reader::new(&asks, false);
    let text = rendered(&mut reader, &asks);
    assert!(
        !text.contains("Keep for sessions started in this folder"),
        "checkbox offered for unkeepable folder:\n{text}"
    );
}

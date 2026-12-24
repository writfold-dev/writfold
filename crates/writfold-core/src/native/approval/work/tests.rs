//! Who makes a work folder, of which folder, and what it covers.
use super::*;
use alloc::vec;

/// Who makes a work folder, of which folder, and what it covers (#1292).
#[test]
fn only_the_operator_makes_a_work_folder_and_it_covers_its_own() {
    let open = WorkPlace {
        holds_home: false,
        holds_tree: false,
        sign_in: false,
        tool_root: false,
        reserved: false,
        unlooked: false,
    };
    let session = Some(Answer::Session);
    assert!(grants_work(WorkBy::Flag, None, open));
    assert!(grants_work(WorkBy::Typed, None, open));
    assert!(grants_work(WorkBy::Box, session, open));
    for answer in [None, Some(Answer::Once), Some(Answer::Refuse)] {
        assert!(!grants_work(WorkBy::Box, answer, open), "{answer:?}");
    }
    assert!(!grants_work(WorkBy::Project, session, open));
    assert!(!grants_work(WorkBy::Call, session, open));
    for barred in [
        WorkPlace {
            holds_home: true,
            ..open
        },
        WorkPlace {
            holds_tree: true,
            ..open
        },
        WorkPlace {
            sign_in: true,
            ..open
        },
        WorkPlace {
            tool_root: true,
            ..open
        },
        WorkPlace {
            reserved: true,
            ..open
        },
        WorkPlace {
            unlooked: true,
            ..open
        },
    ] {
        assert!(!grants_work(WorkBy::Flag, None, barred), "{barred:?}");
    }
    let folder = |path: &[u64], write: bool, secret: bool| Folder {
        path: path.to_vec(),
        write,
        secret,
    };
    let granted = [vec![1, 2]];
    assert!(covers_work(&granted, &[folder(&[1, 2], true, false)]));
    assert!(covers_work(&granted, &[folder(&[1, 2, 3], false, false)]));
    assert!(!covers_work(&granted, &[folder(&[1, 20], true, false)]));
    assert!(!covers_work(&granted, &[folder(&[1], true, false)]));
    assert!(!covers_work(&granted, &[folder(&[1, 2], false, true)]));
    assert!(!covers_work(
        &granted,
        &[folder(&[1, 2], true, false), folder(&[9], false, false)]
    ));
    assert!(!covers_work(&granted, &[]));
    assert!(!covers_work(&[Vec::new()], &[folder(&[1], true, false)]));
}

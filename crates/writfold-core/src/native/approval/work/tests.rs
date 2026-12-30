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

#[test]
fn worktree_grants_only_new_and_forward_matches_commit() {
    use crate::native::approval::{
        Class, LocalGit, Mode, Standing, local_git_class, local_git_standing,
    };
    let open = WorkPlace {
        holds_home: false,
        holds_tree: false,
        sign_in: false,
        tool_root: false,
        reserved: false,
        unlooked: false,
    };
    let folder = |path: &[u64], write: bool, secret: bool| Folder {
        path: path.to_vec(),
        write,
        secret,
    };
    let repo = [10, 20];
    let new_wt = [10, 21];
    assert!(worktree_covers(
        Some(Answer::Session),
        open,
        &repo,
        &new_wt,
        &folder(&[10, 21, 1], true, false),
    ));
    // Shown repository itself is NEVER covered.
    assert!(!worktree_covers(
        Some(Answer::Session),
        open,
        &repo,
        &new_wt,
        &folder(&[10, 20], true, false),
    ));
    // Ancestor of repository is refused.
    assert!(!worktree_covers(
        Some(Answer::Session),
        open,
        &repo,
        &[10],
        &folder(&[10, 20], true, false),
    ));
    // Forward is judged identically to Commit across all modes and declarations.
    assert_eq!(local_git_class(LocalGit::Forward), Class::Commit);
    assert_eq!(
        local_git_class(LocalGit::Forward),
        local_git_class(LocalGit::Commit)
    );
    for mode in [Mode::Confirm, Mode::Auto, Mode::Flow, Mode::Open] {
        for declared in [
            None,
            Some(Standing::Held),
            Some(Standing::Ask),
            Some(Standing::Off),
        ] {
            assert_eq!(
                local_git_standing(mode, LocalGit::Forward, declared),
                local_git_standing(mode, LocalGit::Commit, declared),
            );
        }
    }
}

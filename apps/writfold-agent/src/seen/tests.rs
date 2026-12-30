//! Unit tests for `Seen` (#1584, #1736, #1740).
use super::*;

#[test]
fn read_counts_once_recorded_whole_tracks_coverage_and_write_moves_generation() {
    let seen = Seen::default();
    let file = Path::new("/w/a.rs");
    seen.returned(CallId(1), AgentId(0), file, digest(b"a\nb\nc\n"), 6, 0..2);
    assert_eq!(seen.view(AgentId(0), file), AgentView::None);
    seen.recorded(CallId(1));
    assert!(matches!(
        seen.view(AgentId(0), file),
        AgentView::Had(ref r) if !r.whole && r.own_look && r.generation == 0
    ));
    // Partial reads covering 0..6 add up to a whole view.
    seen.returned(CallId(2), AgentId(0), file, digest(b"a\nb\nc\n"), 6, 2..6);
    seen.recorded(CallId(2));
    assert!(matches!(
        seen.view(AgentId(0), file),
        AgentView::Had(ref r) if r.whole && r.own_look
    ));
    seen.wrote_whole(AgentId(0), file, digest(b"b"));
    assert_eq!(seen.generation(file), 1);
    assert!(matches!(
        seen.view(AgentId(0), file),
        AgentView::Had(ref r) if r.digest == digest(b"b") && r.generation == 1 && r.whole
    ));
}

#[test]
fn resume_rewind_and_poisoned_record_all_give_lost_never_none() {
    let seen = Seen::default();
    let touched = Path::new("/w/touched.rs");
    let untouched = Path::new("/w/untouched.rs");
    seen.wrote_whole(AgentId::MAIN, touched, digest(b"x"));
    seen.resumed(&[AgentId::MAIN]);
    assert_eq!(
        seen.view(AgentId::MAIN, touched),
        AgentView::Lost(LostWhy::Resumed)
    );
    assert_eq!(
        seen.view(AgentId::MAIN, untouched),
        AgentView::Lost(LostWhy::Resumed)
    );

    let seen2 = Seen::default();
    seen2.rewound(AgentId::MAIN);
    assert_eq!(
        seen2.view(AgentId::MAIN, untouched),
        AgentView::Lost(LostWhy::Rewound)
    );

    let seen3 = Seen::default();
    seen3.poison_for_test();
    assert_eq!(
        seen3.view(AgentId::MAIN, untouched),
        AgentView::Lost(LostWhy::Unreadable)
    );
}

#[test]
fn command_renews_none_and_current_never_mends_lost_or_stale_and_never_grants_whole() {
    let seen = Seen::default();
    let file = Path::new("/w/fmt.rs");
    let st0 = Some((10, 100));
    let st1 = Some((12, 200));

    // None -> renewed as named (whole=false, own_look=false).
    seen.renew_by_command(AgentId::MAIN, file, st0, Some(digest(b"v1")), st1, false);
    assert!(matches!(
        seen.view(AgentId::MAIN, file),
        AgentView::Had(ref r) if !r.whole && !r.own_look && r.generation == 1
    ));

    // Lost -> stays lost even after command.
    seen.resumed(&[AgentId::MAIN]);
    seen.renew_by_command(AgentId::MAIN, file, st1, Some(digest(b"v2")), st1, false);
    assert_eq!(
        seen.view(AgentId::MAIN, file),
        AgentView::Lost(LostWhy::Resumed)
    );

    // Stale (another writer moved file) -> stays stale after command.
    let file2 = Path::new("/w/stale.rs");
    let seen2 = Seen::default();
    seen2.returned(CallId(1), AgentId::MAIN, file2, digest(b"a"), 1, 0..1);
    seen2.recorded(CallId(1));
    seen2.moved(file2);
    seen2.renew_by_command(AgentId::MAIN, file2, st0, Some(digest(b"b")), st1, false);
    assert!(matches!(
        seen2.view(AgentId::MAIN, file2),
        AgentView::Had(ref r) if r.generation == 0 && seen2.generation(file2) == 2
    ));

    // Moved while hashing -> Lost, not renewed.
    let file3 = Path::new("/w/raced.rs");
    seen2.renew_by_command(AgentId::MAIN, file3, st0, Some(digest(b"c")), st1, true);
    assert_eq!(
        seen2.view(AgentId::MAIN, file3),
        AgentView::Lost(LostWhy::Unreadable)
    );
}

#[test]
fn siblings_views_are_independent() {
    let seen = Seen::default();
    let file = Path::new("/w/shared.rs");
    seen.returned(CallId(1), AgentId(1), file, digest(b"a\n"), 2, 0..2);
    seen.recorded(CallId(1));
    assert!(matches!(seen.view(AgentId(1), file), AgentView::Had(_)));
    assert_eq!(seen.view(AgentId(2), file), AgentView::None);
    seen.wrote_whole(AgentId(2), file, digest(b"b\n"));
    assert!(matches!(
        seen.view(AgentId(1), file),
        AgentView::Had(ref r) if r.generation == 0
    ));
    assert_eq!(seen.generation(file), 1);
}

#[test]
fn withheld_read_revokes_edit_view_to_lost_and_reread_restores_it() {
    let seen = Seen::default();
    let file = Path::new("/w/secret.rs");
    seen.returned(
        CallId(1),
        AgentId::MAIN,
        file,
        digest(b"fn x() {}\n"),
        10,
        0..10,
    );
    seen.recorded(CallId(1));
    assert!(matches!(
        seen.view(AgentId::MAIN, file),
        AgentView::Had(ref r) if r.whole
    ));

    // Withholding CallId(1) revokes the view to Lost(Withheld).
    seen.withheld(AgentId::MAIN, CallId(1));
    let lost = seen.view(AgentId::MAIN, file);
    assert_eq!(lost, AgentView::Lost(LostWhy::Withheld));
    assert_eq!(lost.to_splice_view(), View::Lost);
    assert_eq!(lost.to_change_held(), Held::Lost);
    let msg = LostWhy::Withheld.refusal("secret.rs");
    assert!(
        msg.contains("withheld") && msg.contains("next: read secret.rs"),
        "{msg}"
    );

    // A fresh read restores the view.
    seen.returned(
        CallId(2),
        AgentId::MAIN,
        file,
        digest(b"fn x() {}\n"),
        10,
        0..10,
    );
    seen.recorded(CallId(2));
    assert!(matches!(
        seen.view(AgentId::MAIN, file),
        AgentView::Had(ref r) if r.whole
    ));
}

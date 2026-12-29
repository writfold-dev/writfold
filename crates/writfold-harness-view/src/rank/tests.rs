use super::*;

/// As the files are ranked.
fn matching<'a>(files: impl Iterator<Item = &'a String>, letters: &str) -> (Vec<String>, usize) {
    let items = files.map(|path| (path.as_str(), path.as_str(), path));
    let (rows, all) = rank(items, letters, Class::NameRun..=Class::PathOrder);
    (rows.into_iter().cloned().collect(), all)
}

#[test]
fn a_source_says_which_classes_it_takes() {
    let names = ["review", "deep-review", "rev", "Reviewer", "r-e-v"];
    let ranked = |classes| {
        rank(
            names.into_iter().map(|name| (name, name, name)),
            "rev",
            classes,
        )
    };
    let (rows, all) = ranked(Class::Exact..=Class::PathRun);
    assert_eq!(
        (rows, all),
        (vec!["rev", "review", "Reviewer", "deep-review"], 4)
    );
    // Without the first two, a name that begins so is one that holds it.
    let (rows, _) = ranked(Class::NameRun..=Class::PathOrder);
    assert_eq!(rows, ["rev", "review", "Reviewer", "deep-review", "r-e-v"]);
}

fn marked(path: &str, letters: &str) -> Vec<&'static str> {
    let path: &'static str = path.to_owned().leak();
    (marks(path, letters).into_iter())
        .filter_map(|(a, b)| path.get(a..b))
        .collect()
}

#[test]
fn the_four_classes_stand_in_order_and_the_shorter_path_first() {
    let files = [
        "s/c/o/p/x.rs",
        "src/scene/opening.rs",
        "scop/e.rs",
        "lib/scope_long.rs",
        "src/scope.rs",
        "a/s_c_o_p.rs",
    ]
    .map(str::to_owned);
    let (rows, all) = matching(files.iter(), "SCOP");
    assert_eq!(all, 6);
    assert_eq!(
        rows,
        [
            "src/scope.rs",
            "lib/scope_long.rs",
            "scop/e.rs",
            "a/s_c_o_p.rs",
            "s/c/o/p/x.rs",
            "src/scene/opening.rs",
        ]
    );
}

#[test]
fn the_matched_letters_gather_at_the_name() {
    assert_eq!(marked("src/scope.rs", "scop"), ["scop"]);
    assert_eq!(marked("src/scene/opening.rs", "scop"), ["sc", "op"]);
    assert_eq!(marked("src/config.rs", "conf"), ["conf"]);
    assert_eq!(marked("é/Éa.rs", "éa"), ["Éa"]);
    assert_eq!(marked("src/config.rs", ""), Vec::<&str>::new());
}

/// Over generated trees and words: a match in the name stands over every
/// match only across folders, and the order does not depend on the order
/// the files came in.
#[test]
fn a_name_match_always_stands_over_a_folder_match() {
    let parts = ["a", "b", "ab", "ba", "c"];
    let mut seed = 11_u64;
    let mut next = |upto: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        usize::try_from(seed >> 33).unwrap_or(0) % upto.max(1)
    };
    for _ in 0..500 {
        let mut files: Vec<String> = (0..next(12))
            .map(|_| {
                let deep = next(4).saturating_add(1);
                let path: Vec<&str> = (0..deep)
                    .map(|_| parts.get(next(parts.len())).copied().unwrap_or("a"))
                    .collect();
                path.join("/")
            })
            .collect();
        files.sort();
        files.dedup();
        let letters = parts.get(next(parts.len())).copied().unwrap_or("a");
        let (rows, _) = matching(files.iter(), letters);
        let in_name = |path: &String| path.rsplit('/').next().is_some_and(|n| n.contains(letters));
        let first_other = rows.iter().position(|path| !in_name(path));
        let after = rows.iter().skip(first_other.unwrap_or(rows.len()));
        assert!(
            after.into_iter().all(|path| !in_name(path)),
            "{letters} {rows:?}"
        );
        files.reverse();
        assert_eq!(matching(files.iter(), letters).0, rows);
    }
}

#[test]
fn a_large_tree_keeps_the_best_rows_and_counts_the_rest() {
    let files: Vec<String> = (0..1000).map(|n| format!("d/{n:04}.rs")).collect();
    let (rows, all) = matching(files.iter().rev(), "rs");
    assert_eq!((rows.len(), all), (KEPT, 1000));
    assert_eq!(rows.first().map(String::as_str), Some("d/0000.rs"));
    assert_eq!(rows.last().map(String::as_str), Some("d/0199.rs"));
}

#[test]
fn without_letters_the_sources_own_order_stands() {
    let rows = ["longest name", "ab", "middle"];
    let items = || {
        rows.iter()
            .enumerate()
            .map(|(order, name)| (*name, order, *name))
    };
    let all = Class::Exact..=Class::PathOrder;
    assert_eq!(rank(items(), "", all.clone()).0, rows);
    // The shorter first counts once there is a letter.
    assert_eq!(rank(items(), "e", all).0, ["middle", "longest name"]);
}

/// All seven classes stand in order: Exact < Prefix < NameRun < PathPrefix <
/// PathRun < NameOrder < PathOrder (#1686).
#[test]
fn all_seven_classes_stand_in_order() {
    let files = [
        "vendor/crates/a/z.rs",
        "crates/a/very/long/path.rs",
        "x/crates_a_mid.rs",
        "x/crates_a",
    ];
    let items = files.iter().map(|p| (*p, *p, *p));
    let (rows, _) = rank(items, "crates/a", Class::Exact..=Class::PathOrder);
    // `crates/a/very/long/path.rs` is PathPrefix, beating shorter `vendor/crates/a/z.rs` (PathRun).
    assert_eq!(rows.first().copied(), Some("crates/a/very/long/path.rs"));
    assert_eq!(rows.get(1).copied(), Some("vendor/crates/a/z.rs"));
    assert_eq!(class("crates/a/x.rs", "crates/a"), Some(Class::PathPrefix));
    assert_eq!(
        class("vendor/crates/a/x.rs", "crates/a"),
        Some(Class::PathRun)
    );
    assert_eq!(class("src/a", "a"), Some(Class::Exact));
    assert_eq!(class("src/ab", "a"), Some(Class::Prefix));
    assert_eq!(class("src/ba", "a"), Some(Class::NameRun));
}

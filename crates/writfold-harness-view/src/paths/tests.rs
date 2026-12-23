use super::*;

fn tree() -> BTreeSet<String> {
    [
        "src/net/retry.rs",
        "src/retry/mod.rs",
        "a/x.rs",
        "b/x.rs",
        "README.md",
    ]
    .map(str::to_owned)
    .into()
}

#[test]
fn an_at_begins_a_word_only_where_a_path_can_begin() {
    let at = |text: &str| word(text, text.len()).map(|word| (word.at, word.letters));
    assert_eq!(at("@"), Some((0, String::new())));
    assert_eq!(at("see @src/a"), Some((4, "src/a".to_owned())));
    assert_eq!(at("see (@a"), Some((5, "a".to_owned())));
    assert_eq!(at("é \"@a"), Some((4, "a".to_owned())));
    assert_eq!(at("ops@example.org"), None);
    assert_eq!(at("@a done"), None);
    // The cursor in the middle: the whole word is the letters.
    assert_eq!(
        word("@abc", 2).map(|word| word.letters),
        Some("abc".to_owned())
    );
}

#[test]
fn a_typed_name_is_a_path_only_with_every_fact() {
    let files = tree();
    let typed = |by_keys, open, letters: &str| {
        let names = named(&files, letters);
        Picked::typed(Typed {
            by_keys,
            open,
            letters,
            names: &names,
        })
        .map(|picked| picked.path().to_owned())
    };
    assert_eq!(
        typed(true, true, "src/net/retry.rs"),
        Some("src/net/retry.rs".to_owned())
    );
    assert_eq!(
        typed(true, true, "retry.rs"),
        Some("src/net/retry.rs".to_owned())
    );
    // A pasted letter, a list closed by Esc.
    assert_eq!(typed(false, true, "README.md"), None);
    assert_eq!(typed(true, false, "README.md"), None);
    // Nothing, two, and outside the tree.
    assert_eq!(typed(true, true, "lru_cache"), None);
    assert_eq!(typed(true, true, "x.rs"), None);
    for outside in ["/etc/passwd", "~/x", "../x", "a/../b/x.rs"] {
        let names = vec![outside.to_owned()];
        let facts = Typed {
            by_keys: true,
            open: true,
            letters: outside,
            names: &names,
        };
        assert_eq!(Picked::typed(facts), None, "{outside}");
    }
}

#[test]
fn a_match_in_the_name_stands_first_and_the_case_is_not_read() {
    let (rows, all) = matching(tree().iter(), "RET");
    assert_eq!(rows, ["src/net/retry.rs", "src/retry/mod.rs"]);
    assert_eq!(all, 2);
}

#[test]
fn rows_for_letters_that_changed_are_dropped() {
    let mut files = Files::default();
    let at = |letters: &str| {
        Some(Word {
            at: 0,
            letters: letters.to_owned(),
        })
    };
    assert!(files.now(at("r")));
    assert!(files.now(at("re")));
    let late = |letters: &str, path: &str| Found {
        letters: letters.to_owned(),
        paths: vec![path.to_owned()],
        all: 1,
        listing: false,
    };
    files.found(late("r", "old"));
    assert!(!files.ready() && files.focused().is_none());
    files.found(late("re", "new"));
    assert_eq!(files.focused(), Some("new".to_owned()));
    assert!(!files.now(at("re")));
}

fn listed(width: usize, letters: &str, paths: &[&str], listing: bool) -> Vec<String> {
    let mut files = Files::default();
    files.now(Some(Word {
        at: 0,
        letters: letters.to_owned(),
    }));
    files.found(Found {
        letters: letters.to_owned(),
        paths: paths.iter().map(|path| (*path).to_owned()).collect(),
        all: paths.len(),
        listing,
    });
    let room = Room {
        draw: crate::markdown::Draw::Full,
        width,
        measure: |_| 1,
    };
    files
        .lines(room)
        .iter()
        .map(|line| line.text.clone())
        .collect()
}

const DEEP: &str = "crates/writfold-harness-view/src/presentation/retry_policy_for_requests.rs";

/// Golden frames of the list's rows. A long path is cut at its end here;
/// keeping the file's name is #1044.
#[test]
fn the_list_at_80_and_60_columns() {
    let paths = ["src/net/retry.rs", "src/retry/mod.rs", DEEP];
    let head = "  files · enter picks · esc closes";
    assert_eq!(
        listed(80, "retry", &paths, false),
        [
            head,
            "❯ src/net/retry.rs",
            "  src/retry/mod.rs",
            "  crates/writfold-harness-view/src/presentation/retry_policy_for_requests.rs",
        ]
    );
    assert_eq!(
        listed(60, "retry", &paths, false),
        [
            head,
            "❯ src/net/retry.rs",
            "  src/retry/mod.rs",
            "  crates/writfold-harness-view/src/presentation/retry_polic…",
        ]
    );
    assert_eq!(
        listed(60, "zzz", &[], false),
        [head, "  no file holds `zzz` · enter sends"]
    );
    // Before the walk ends there is nothing to say but that it runs.
    assert_eq!(
        listed(60, "", &[], true),
        ["  files · enter picks · esc closes · listing…"]
    );
}

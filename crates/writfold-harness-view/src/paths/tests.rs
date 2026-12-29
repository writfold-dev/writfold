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
    let at = |text: &str| word_at(text, text.len(), &[]).map(|word| (word.at, word.letters));
    assert_eq!(at("@"), Some((0, String::new())));
    assert_eq!(at("see @src/a"), Some((4, "src/a".to_owned())));
    assert_eq!(at("see (@a"), Some((5, "a".to_owned())));
    assert_eq!(at("é \"@a"), Some((4, "a".to_owned())));
    assert_eq!(at("ops@example.org"), None);
    assert_eq!(at("@a done"), None);
    // The cursor in the middle: the whole word is the letters.
    assert_eq!(
        word_at("@abc", 2, &[]).map(|word| word.letters),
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

/// A bare `@` has no letters to rank by: the files' own order stands, the
/// shorter path first.
#[test]
fn without_letters_the_shorter_path_stands_first() {
    let files = ["a/long/path.rs", "b.rs", "a.rs"].map(str::to_owned);
    let (rows, all) = matching(files.iter(), "");
    assert_eq!(
        (rows, all),
        (
            vec!["a.rs".into(), "b.rs".into(), "a/long/path.rs".into()],
            3
        )
    );
}

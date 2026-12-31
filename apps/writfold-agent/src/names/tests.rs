use super::*;

fn held_with(
    files: BTreeSet<String>,
    walking: bool,
) -> (Held, Queue<Input>, mpsc::UnboundedReceiver<Ask>) {
    let to = Queue::new(64);
    let rows = to.clone();
    let (back, walked) = mpsc::unbounded_channel();
    let mut held = Held::new(PathBuf::from("/nowhere"), to, back, Duration::ZERO);
    held.store = Store::for_files(&files);
    held.matcher.prepare(&held.store);
    held.files = Arc::new(files);
    held.walking = walking;
    (held, rows, walked)
}

fn run_all_slices(held: &mut Held, now: Instant) {
    while held.matching {
        held.step_slice(SLICE_SIZE, now);
    }
}

#[test]
fn letters_typed_while_the_list_is_open_walk_the_tree_once() {
    let (mut held, _rows, mut walked) = held_with(BTreeSet::new(), false);
    let now = Instant::now();
    for (at, letters) in ["r", "re", "ret", "retr", "retry", "retry."]
        .into_iter()
        .enumerate()
    {
        held.take(
            Ask::Rows {
                letters: letters.to_owned(),
                opened: at == 0,
            },
            now,
        );
        run_all_slices(&mut held, now);
    }
    assert!(walked.blocking_recv().is_some(), "the walk ends");
    drop(held);
    assert!(walked.blocking_recv().is_none(), "there was only one");
}

#[test]
fn a_letter_is_answered_while_the_walk_runs() {
    let (mut held, rows, _walked) = held_with(BTreeSet::new(), true);
    let now = Instant::now();
    held.take(
        Ask::Rows {
            letters: "a".to_owned(),
            opened: true,
        },
        now,
    );
    run_all_slices(&mut held, now);
    let found = Found {
        letters: "a".to_owned(),
        listing: true,
        ..Found::default()
    };
    assert_eq!(rows.recv(), Some(Input::File(Said::Rows(found))));
}

#[test]
fn no_row_before_the_walk_ends_is_said_to_be_listing() {
    let files: BTreeSet<String> = ["a.rs".to_owned()].into();
    let (mut held, rows, _walked) = held_with(files, true);
    let now = Instant::now();
    let mut said = |letters: &str| {
        held.take(
            Ask::Rows {
                letters: letters.to_owned(),
                opened: false,
            },
            now,
        );
        run_all_slices(&mut held, now);
        match rows.recv() {
            Some(Input::File(Said::Rows(found))) => Some((found.all, found.listing)),
            _ => None,
        }
    };
    assert_eq!(said("a"), Some((1, false)));
    assert_eq!(said("b"), Some((0, true)));
}

#[test]
fn store_matches_paths_matching_rows_and_counts_identically() {
    let files: BTreeSet<String> = [
        "README.md",
        "src/main.rs",
        "src/net/retry.rs",
        "src/retry/mod.rs",
        "crates/a/very/long/path.rs",
        "vendor/crates/a/z.rs",
        "a/x.rs",
        "b/x.rs",
        "src/",
        "src/net/",
        "é/Éa.rs",
    ]
    .map(str::to_owned)
    .into();
    let store = Store::for_files(&files);
    let mut matcher = Matcher::new();
    matcher.prepare(&store);
    for query in [
        "", "r", "re", "ret", "retry", "crates/a", "x", "x.rs", "net", "éa", "zzq",
    ] {
        let (expected_rows, expected_all) = paths::matching(files.iter(), query);
        let all = matcher.key(&store, query, false, true);
        let got_rows: Vec<String> = matcher.rows(&store).map(str::to_owned).collect();
        assert_eq!(all, expected_all, "count mismatch for {query:?}");
        assert_eq!(got_rows, expected_rows, "rows mismatch for {query:?}");
    }
}

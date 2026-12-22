use super::*;

fn file(name: &str, yours: bool, bytes: u64, digest: &str) -> File {
    File {
        name: name.into(),
        yours,
        bytes,
        digest: format!("sha256:{digest}"),
    }
}

fn told() -> Told {
    Told {
        files: vec![
            file("~/workspace/AGENTS.md", true, 3_480, "91aa000000000f3e"),
            file("AGENTS.md@4f2a91c", false, 2_100, "5be100000000c20a"),
        ],
        skipped: vec![(
            "CLAUDE.md".into(),
            "AGENTS.md is beside it and differs".into(),
        )],
    }
}

#[test]
fn the_rows_name_each_file_whose_it_is_and_what_was_left_out() {
    assert_eq!(
        rows(&told(), None),
        "~/workspace/AGENTS.md · yours · 3.4 KiB · sha256 91aa…0f3e\n\
         AGENTS.md@4f2a91c · the project's · 2.1 KiB · sha256 5be1…c20a\n\
         not loaded: CLAUDE.md, because AGENTS.md is beside it and differs\n\
         # coverage=complete files=2 bytes=5580"
    );
}

#[test]
fn a_resumed_session_says_what_moved_and_only_that() {
    let before = told();
    assert!(!rows(&before, Some(&before)).contains("last ran"));
    let mut now = told();
    now.files[1] = file("AGENTS.md@worktree", false, 2_100, "777700000000c20a");
    now.files.remove(0);
    now.files
        .push(file("sub/AGENTS.md@worktree", false, 10, "ab"));
    let text = rows(&now, Some(&before));
    assert!(text.contains("AGENTS.md@worktree · the project's · 2.1 KiB · sha256 7777…c20a · changed since this session last ran"), "{text}");
    assert!(
        text.contains("sub/AGENTS.md@worktree · the project's · 10 B · sha256 ab · new since"),
        "{text}"
    );
    assert!(
        text.contains("no longer loaded: ~/workspace/AGENTS.md"),
        "{text}"
    );
}

#[test]
fn a_size_never_reads_smaller_than_it_is() {
    for (bytes, want) in [
        (0, "0 B"),
        (1_023, "1023 B"),
        (1_024, "1.0 KiB"),
        (1_025, "1.1 KiB"),
        (32_768, "32.0 KiB"),
        (32_769, "32.1 KiB"),
    ] {
        assert_eq!(size(bytes), want);
    }
}

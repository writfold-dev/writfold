use super::*;

#[test]
fn a_subcommand_runs_only_where_the_table_has_it() {
    let kinds = [
        Does::Reads,
        Does::Tree(Programs::Off),
        Does::Writes(Programs::Off),
    ];
    for does in kinds {
        for subcommand in list(does) {
            for other in kinds {
                // `hash-object` hashes handed bytes or a file's, and
                // stores them; `config` and `status` also appear in
                // `Writes` strictly for #1781's untracked cache setup.
                let shared = *subcommand == "hash-object"
                    || (*subcommand == "config" && matches!(other, Does::Reads | Does::Writes(_)))
                    || (*subcommand == "worktree"
                        && matches!(other, Does::Reads | Does::Writes(_)))
                    || (*subcommand == "status"
                        && matches!(other, Does::Tree(_) | Does::Writes(_)));
                let listed = other == does || shared;
                assert_eq!(
                    allowed(other, subcommand).is_ok(),
                    listed,
                    "{other:?} {subcommand}"
                );
            }
        }
        for never in ["push", "fetch", "clone", "-c", "--git-dir", "!sh"] {
            assert!(allowed(does, never).is_err(), "{does:?} {never}");
        }
    }
}

#[test]
fn a_read_does_not_write_through_its_arguments() {
    let ask = |does, sub, args: &[&str]| {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        arguments(does, sub, &args).is_ok()
    };
    assert!(ask(Does::Reads, "config", &["--get", "a.b"]));
    assert!(!ask(Does::Reads, "config", &["a.b", "c"]));
    assert!(ask(Does::Reads, "worktree", &["list", "--porcelain"]));
    assert!(!ask(Does::Reads, "worktree", &["remove", "/tmp/wt"]));
    assert!(ask(
        Does::Writes(Programs::Off),
        "merge-tree",
        &["--write-tree", "--name-only", "HEAD", "topic"]
    ));
    assert!(!ask(
        Does::Writes(Programs::Off),
        "merge-tree",
        &["--merge-base=HEAD", "a", "b"]
    ));
    assert!(ask(
        Does::Writes(Programs::Off),
        "config",
        &["--local", "core.untrackedCache", "true"]
    ));
    assert!(!ask(
        Does::Writes(Programs::Off),
        "config",
        &["--local", "core.fsmonitor", "evil"]
    ));
    assert!(ask(Does::Reads, "symbolic-ref", &["--short", "-q", "HEAD"]));
    assert!(!ask(Does::Reads, "symbolic-ref", &["HEAD", "refs/heads/x"]));
    assert!(ask(
        Does::Reads,
        "hash-object",
        &["--stdin", "--no-filters"]
    ));
    assert!(!ask(Does::Reads, "hash-object", &["--stdin-paths"]));
    assert!(!ask(Does::Tree(Programs::Off), "hash-object", &["-w", "f"]));
    let refresh = Does::Refresh(Programs::Off);
    assert!(ask(refresh, "update-index", &["-q", "--refresh"]));
    assert!(!ask(refresh, "update-index", &["--add", "f"]));
    let diff = |arg| ask(Does::Tree(Programs::Off), "diff", &[arg]);
    for more in [
        "--output=f",
        "--outp=f",
        "--ext-diff",
        "--textc",
        "--filters",
        "--show-sig",
        "--submodule=diff",
        "--format=%G?",
        "--ignore-submodules=none",
        "--ignore-sub=untracked",
    ] {
        assert!(!diff(more), "{more}");
    }
    for fine in [
        "--no-ext-diff",
        "--no-textconv",
        "--ignore-submodules=all",
        "--ignore-space-change",
        "--output-indicator-new=+",
        "--show-toplevel",
        "--submodule=short",
        "--text",
        "--filter=blob:none",
        "100%Good.txt",
    ] {
        assert!(diff(fine), "{fine}");
    }
    assert!(diff("--") && ask(Does::Reads, "log", &["--", "--output"]));
    assert!(!ask(
        Does::Writes(Programs::Off),
        "switch",
        &["--ignore-submodules=none"]
    ));
}

#[test]
fn update_ref_only_makes_a_new_branch() {
    let does = Does::Writes(Programs::Off);
    let ask = |args: &[&str]| {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        arguments(does, "update-ref", &args).is_ok()
    };
    assert!(ask(&["refs/heads/topic", "abc", ""]));
    for args in [
        &["refs/heads/topic", "abc"][..],
        &["refs/heads/topic", "abc", "def"],
        &["refs/tags/v1", "abc", ""],
        &["HEAD", "abc", ""],
        &["-d", "refs/heads/topic", ""],
    ] {
        assert!(!ask(args), "{args:?}");
    }
}

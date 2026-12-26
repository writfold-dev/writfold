use super::{Publication, held, line, of_status};
use writfold_core::guard::Fact;
use writfold_core::guard::require::Upstream;
use writfold_domain::{GitObjectFormat, GitObjectId};
use writfold_runtime::git::{KbDirty, KbStatus};

fn status(ab: Option<(u64, u64)>, dirty: &[&str]) -> KbStatus {
    KbStatus {
        head: GitObjectId::new(GitObjectFormat::Sha1, "0".repeat(40)).ok(),
        branch: Some("main".into()),
        upstream: ab.map(|_| "origin/main".to_owned()),
        ab,
        dirty: dirty
            .iter()
            .map(|p| KbDirty {
                path: (*p).to_owned(),
                origin: None,
                mode: None,
                head: None,
            })
            .collect(),
        unmerged: false,
    }
}

#[test]
fn published_only_when_tracked_and_nothing_held() {
    let p = of_status(&status(Some((0, 4)), &[]), "");
    assert_eq!(p.fact(), Fact::Met);
    assert_eq!(line(&p, true), None);
}

#[test]
fn ahead_files_and_run_directories_are_named() {
    let dirty = [
        "runs/run-20261102T080000Z-aaaaaa/manifest.json",
        "runs/run-20261102T080000Z-aaaaaa/run.json",
        "runs/run-20261120T080000Z-bbbbbb/manifest.json",
        "notes/x.md",
    ];
    let p = of_status(&status(Some((3, 0)), &dirty), "");
    assert_eq!(p.fact(), Fact::Unmet);
    assert_eq!(
        held(&p),
        "3 commits not on origin/main and 4 uncommitted files (2 run directories never committed)"
    );
    let text = line(&p, true).unwrap_or_default();
    assert!(
        text.starts_with("KB has 3 commits not on origin/main"),
        "{text}"
    );
    assert!(
        text.contains("Oldest: run-20261102T080000Z-aaaaaa, created 2026-11-02."),
        "{text}"
    );
}

#[test]
fn one_commit_ahead_is_a_witness() {
    let p = of_status(&status(Some((1, 0)), &[]), "");
    assert_eq!(held(&p), "1 commit not on origin/main");
    assert!(line(&p, true).is_some());
}

#[test]
fn a_kb_under_a_prefix_counts_its_runs() {
    let p = of_status(
        &status(Some((0, 0)), &["kb/runs/run-1/manifest.json"]),
        "kb/",
    );
    assert_eq!(p.runs, ["run-1"]);
}

#[test]
fn no_upstream_speaks_only_when_a_remote_exists() {
    let p = of_status(&status(None, &["notes/x.md"]), "");
    assert_eq!(p.upstream, Upstream::Absent);
    assert_eq!(p.fact(), Fact::Unmet);
    assert_eq!(line(&p, false), None);
    let text = line(&p, true).unwrap_or_default();
    assert!(
        text.starts_with("KB branch tracks no upstream: its commits and 1 uncommitted file"),
        "{text}"
    );
}

#[test]
fn an_unreadable_clone_says_nothing() {
    let mut s = status(Some((2, 0)), &[]);
    s.branch = None;
    let p = of_status(&s, "");
    assert_eq!(p.upstream, Upstream::Unreadable);
    assert_eq!(p.fact(), Fact::Unknown);
    assert_eq!(line(&p, true), None);
    let empty = Publication { files: 0, ..p };
    assert_eq!(line(&empty, true), None);
}

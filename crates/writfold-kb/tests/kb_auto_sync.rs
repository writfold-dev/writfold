//! Acceptance tests for #1779: user push consent (`--allow-push`), owed-by-refs
//! (all 9 cases), address/branch/tag safety, rewound remote, another branch,
//! hook fact entries (no model text), hook `systemMessage`, and harness status line.
#[path = "kb_auto_sync/hooks.rs"]
mod hooks;
mod support;

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use support::{NOW, TestResult, git};
use writfold_core::author::Witness;
use writfold_kb::gate::contain::{Contain, Door};
use writfold_kb::sync::SyncOptions;
use writfold_kb::sync::child::{ChildStep, owed_count, run_child_with_probe};
use writfold_kb::workspace::sync_config::{with_config_dir, write_push_allow};
use writfold_kb::workspace::sync_state::SyncState;
use writfold_kb::workspace::{GitTool, HostWitness, discover};
use writfold_kb::write::Write;
use writfold_kb::write::record::Ticket;
use writfold_kb::{Request, Verb};
use writfold_runtime::git::{SyncRepo, kb_sync_upstream};
use writfold_runtime::testdir::Dir;

struct AutoWorld {
    _dir: Dir,
    cfg: PathBuf,
    origin: PathBuf,
    a: PathBuf,
    b: PathBuf,
}

impl AutoWorld {
    fn new(name: &str) -> TestResult<Self> {
        let dir = Dir::new(name)?;
        let base = dir.path().to_path_buf();
        let cfg = base.join("xdg");
        std::fs::create_dir_all(&cfg)?;
        let origin = base.join("origin.git");
        let seed = base.join("seed");
        git(&base, &["init", "-q", "--bare", "-b", "main", "origin.git"])?;
        git(
            &base,
            &["clone", "-q", &origin.display().to_string(), "seed"],
        )?;
        configure_git(&seed)?;
        let init = Request {
            verb: Verb::Init(writfold_kb::init::Init {
                dir: None,
                example: None,
                dry_run: false,
            }),
            kb: None,
            cwd: seed.clone(),
            budget: writfold_kb::DEFAULT_BUDGET,
            cursor: None,
            json: false,
            now: Some(NOW),
            probe: writfold_kb::write::no_probe,
            contain: Contain::default(),
        };
        assert_eq!(writfold_kb::run(&init)?.exit, 0);
        std::fs::write(
            seed.join(".writfold/kb.toml"),
            "schema = \"writfold-kb/1\"\ncommit = \"each-write\"\nproposals = \"tracked\"\npush = \"after-write\"\n",
        )?;
        git(&seed, &["add", "-A"])?;
        git(&seed, &["commit", "-q", "-m", "enable after-write push"])?;
        git(&seed, &["push", "-q", "-u", "origin", "main"])?;
        let a = base.join("clone-a");
        let b = base.join("clone-b");
        git(
            &base,
            &["clone", "-q", &origin.display().to_string(), "clone-a"],
        )?;
        git(
            &base,
            &["clone", "-q", &origin.display().to_string(), "clone-b"],
        )?;
        configure_git(&a)?;
        configure_git(&b)?;
        Ok(Self {
            _dir: dir,
            cfg,
            origin,
            a,
            b,
        })
    }

    fn url(&self) -> String {
        self.origin.display().to_string()
    }
}

fn configure_git(repo: &Path) -> TestResult {
    git(repo, &["config", "user.name", "test"])?;
    git(repo, &["config", "user.email", "test@example.invalid"])?;
    Ok(())
}

fn req(kb: &Path, verb: Verb, witness: Option<Witness>, now: i64) -> Request {
    let mut contain = Contain::default();
    if let Some(w) = witness {
        contain.door = Door::Agent;
        contain.witness = Some(HostWitness {
            witness: w,
            session: None,
            agent: None,
            model: None,
        });
    }
    Request {
        verb,
        kb: Some(kb.to_path_buf()),
        cwd: kb.to_path_buf(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(now),
        probe: writfold_kb::write::no_probe,
        contain,
    }
}

fn record_ticket(kb: &Path, id: &str, now: i64) -> TestResult<String> {
    let v = Verb::Write(Write::Ticket(Ticket {
        ticket: id.into(),
        title: format!("Auto sync ticket {id}"),
        ..Ticket::default()
    }));
    let out = writfold_kb::run(&req(kb, v, None, now))?;
    assert_eq!(out.exit, 0, "{}", out.text);
    Ok(out.text)
}

fn owed_in(kb: &Path) -> TestResult<usize> {
    let ws = discover(Some(kb), kb)?;
    let repo = ws.repo.as_ref().ok_or("repo")?;
    let tool = GitTool::locate()?;
    let git_exe = tool.admit()?;
    let sync_repo = SyncRepo {
        git_dir: &repo.git_dir,
        work_tree: &repo.work_tree,
        timeout: Duration::from_secs(10),
    };
    let cancelled = AtomicBool::new(false);
    let up = kb_sync_upstream(&git_exe, sync_repo, "main", &cancelled)?.ok_or("upstream")?;
    Ok(owed_count(&git_exe, sync_repo, &up, &cancelled))
}

fn run_auto_child(kb: &Path, now: i64) -> TestResult {
    let ws = discover(Some(kb), kb)?;
    run_child_with_probe(
        &ws,
        &SyncOptions {
            quiet: true,
            automatic: true,
            timeout: Some(Duration::from_secs(10)),
            window: Some(Duration::ZERO),
            ..Default::default()
        },
        now,
        |_: ChildStep| {},
    )?;
    Ok(())
}

/// Without operator consent, every verb says `sync=off`; `--allow-push` is
/// refused for model and unwitnessed (naming the exact config line) and
/// succeeds for operator (`Witness::Typed`).
#[test]
fn consent_required_and_allow_push_is_operator_only() -> TestResult {
    let w = AutoWorld::new("auto-consent")?;
    with_config_dir(&w.cfg, || -> TestResult {
        let out = record_ticket(&w.a, "AUT-1", NOW + 1)?;
        assert!(out.contains("sync=off"), "{out}");
        assert!(
            out.contains("allow it with writfold kb sync --allow-push"),
            "{out}"
        );
        // Unwitnessed CLI refused, naming the exact config line.
        let allow_verb = Verb::Sync(SyncOptions {
            allow_push: true,
            ..Default::default()
        });
        let err_unwit = writfold_kb::run(&req(&w.a, allow_verb.clone(), None, NOW + 2))
            .err()
            .ok_or("unwitnessed --allow-push must be refused")?;
        assert!(err_unwit.to_string().contains("[push]"), "{err_unwit}");
        assert!(err_unwit.to_string().contains(&w.url()), "{err_unwit}");
        // Model witness refused too.
        let err_model = writfold_kb::run(&req(
            &w.a,
            allow_verb.clone(),
            Some(Witness::Harness),
            NOW + 2,
        ))
        .err()
        .ok_or("model --allow-push must be refused")?;
        assert!(
            err_model.to_string().contains("only the operator"),
            "{err_model}"
        );
        // Operator witness succeeds and writes config.toml.
        let ok = writfold_kb::run(&req(&w.a, allow_verb, Some(Witness::Typed), NOW + 3))?;
        assert_eq!(ok.exit, 0, "{}", ok.text);
        assert!(
            ok.text.contains("including your own commits"),
            "{}",
            ok.text
        );
        let cfg_text = std::fs::read_to_string(w.cfg.join("writfold/config.toml"))?;
        assert!(
            cfg_text.contains(&format!("{} main", w.url())),
            "{cfg_text}"
        );
        Ok(())
    })
}

/// All 9 rows of owed / not-owed computed strictly from Git refs (no mark).
#[test]
fn owed_and_not_owed_nine_cases() -> TestResult {
    let w = AutoWorld::new("auto-owed")?;
    with_config_dir(&w.cfg, || -> TestResult {
        write_push_allow(&w.url(), "main")?;
        // 7. Fresh clone -> not owed (0).
        assert_eq!(owed_in(&w.a)?, 0);
        // 1. Writfold write -> owed (1).
        record_ticket(&w.a, "AUT-10", NOW + 1)?;
        assert_eq!(owed_in(&w.a)?, 1);
        // 6. Push by hand -> not owed (0).
        git(&w.a, &["push", "-q", "origin", "main"])?;
        assert_eq!(owed_in(&w.a)?, 0);
        // 2. Commit by hand -> owed (1).
        std::fs::write(w.a.join("manual.txt"), "hi\n")?;
        git(&w.a, &["add", "manual.txt"])?;
        git(&w.a, &["commit", "-q", "-m", "hand"])?;
        assert_eq!(owed_in(&w.a)?, 1);
        // 9. Reset by hand to older commit -> not owed (0).
        git(&w.a, &["reset", "-q", "--hard", "HEAD~1"])?;
        assert_eq!(owed_in(&w.a)?, 0);
        // 8. Second clone pushes -> 5. fetch by hand without merge -> not owed (0).
        git(&w.b, &["pull", "-q", "--ff-only", "origin", "main"])?;
        record_ticket(&w.b, "AUT-11", NOW + 2)?;
        git(&w.b, &["push", "-q", "origin", "main"])?;
        git(&w.a, &["fetch", "-q", "origin"])?;
        assert_eq!(owed_in(&w.a)?, 0);
        // 4. Fast-forward pull -> not owed (0).
        git(&w.a, &["merge", "-q", "--ff-only", "origin/main"])?;
        assert_eq!(owed_in(&w.a)?, 0);
        // 3. Merge commit -> owed (1+).
        git(&w.a, &["checkout", "-q", "-b", "side"])?;
        std::fs::write(w.a.join("side.txt"), "s\n")?;
        git(&w.a, &["add", "side.txt"])?;
        git(&w.a, &["commit", "-q", "-m", "side"])?;
        git(&w.a, &["checkout", "-q", "main"])?;
        git(
            &w.a,
            &["merge", "-q", "--no-ff", "-m", "merge side", "side"],
        )?;
        assert!(owed_in(&w.a)? >= 1);
        Ok(())
    })
}

/// Push URL differing from fetch URL, rewritten URL, tags/other branches, and
/// rewound remote are all stopped/contained safely.
#[test]
fn address_mismatch_tags_and_rewound_remote() -> TestResult {
    let w = AutoWorld::new("auto-safety")?;
    with_config_dir(&w.cfg, || -> TestResult {
        write_push_allow(&w.url(), "main")?;
        // Configure tag + extra branch + push.followTags = true: only main arrives.
        record_ticket(&w.a, "AUT-20", NOW + 1)?;
        git(&w.a, &["config", "push.followTags", "true"])?;
        git(&w.a, &["tag", "-a", "v-test", "-m", "tag"])?;
        git(&w.a, &["branch", "extra-branch"])?;
        run_auto_child(&w.a, NOW + 2)?;
        assert_eq!(git(&w.origin, &["tag", "-l"])?, "");
        let branches = git(&w.origin, &["branch"])?;
        assert!(!branches.contains("extra-branch"), "{branches}");
        // Mismatched pushurl -> stopped:address, nothing pushed to rogue bare repo.
        let rogue = w.origin.parent().ok_or("parent")?.join("rogue.git");
        git(
            w.origin.parent().ok_or("p")?,
            &["init", "-q", "--bare", "rogue.git"],
        )?;
        git(
            &w.a,
            &[
                "remote",
                "set-url",
                "--push",
                "origin",
                &rogue.display().to_string(),
            ],
        )?;
        record_ticket(&w.a, "AUT-21", NOW + 3)?;
        run_auto_child(&w.a, NOW + 4)?;
        let st = SyncState::load_from(&w.a.join(".git/writfold")).ok_or("state")?;
        assert_eq!(st.status, "stopped:address");
        assert!(git(&rogue, &["branch"])?.trim().is_empty());
        // Restore pushurl, rewind origin by 1 commit -> stopped:rewound, nothing pushed.
        git(&w.a, &["remote", "set-url", "--push", "origin", &w.url()])?;
        let prev = git(&w.origin, &["rev-parse", "main~1"])?;
        git(&w.origin, &["update-ref", "refs/heads/main", &prev])?;
        run_auto_child(&w.a, NOW + 5)?;
        let st = SyncState::load_from(&w.a.join(".git/writfold")).ok_or("state")?;
        assert_eq!(st.status, "stopped:rewound");
        assert_eq!(st.held_branch, None);
        assert_eq!(git(&w.origin, &["rev-parse", "main"])?, prev);
        Ok(())
    })
}

/// Another branch (3 writes -> no push, says `3 commits of Writfold on BRANCH
/// are not sent`; after manual merge into main, owed & pushed).
#[test]
fn wrong_branch_reports_commits_and_pushes_after_merge() -> TestResult {
    let w = AutoWorld::new("auto-branch")?;
    with_config_dir(&w.cfg, || -> TestResult {
        write_push_allow(&w.url(), "main")?;
        git(&w.a, &["checkout", "-q", "-b", "scratch"])?;
        let mut last = String::new();
        for n in 1..=3 {
            last = record_ticket(&w.a, &format!("AUT-3{n}"), NOW + n)?;
        }
        assert!(
            last.contains("3 commits of Writfold on scratch are not sent"),
            "{last}"
        );
        // Merge by hand into main: now owed by refs alone, and child pushes them.
        git(&w.a, &["checkout", "-q", "main"])?;
        git(&w.a, &["merge", "-q", "--ff-only", "scratch"])?;
        assert_eq!(owed_in(&w.a)?, 3);
        run_auto_child(&w.a, NOW + 10)?;
        assert_eq!(owed_in(&w.a)?, 0);
        Ok(())
    })
}

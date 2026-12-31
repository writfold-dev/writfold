//! `gate verify <receipt>`: re-run a receipt's recorded argv at its
//! recorded commit, in a temporary detached worktree of the subject, and
//! say whether the outcome agrees. The current definition is not read: the
//! receipt is checked against itself. A receipt taken on a dirty subject
//! cannot be reproduced from a commit and is reported unverifiable. Nothing
//! is written to the KB; the worktree is removed afterwards.
use super::receipt::{self, Receipt};
use super::{exec, subject};
use crate::emit::Answers as _;
use crate::emit::{Answer, Output, Row};
use crate::error::{KbError, Result};
use crate::place::Place;
use crate::session::Session;
use crate::stale::repos;
use crate::time;
use crate::workspace::{CANCELLED, GitTool, Workspace, budgets};
use std::path::{Path, PathBuf};
use writfold_core::gate::Outcome;
use writfold_runtime::git::start::Programs;
use writfold_runtime::git::{GitExecutable, KbRepository, kb_commit};

/// The receipt file: as given (relative to the KB root, else to the
/// working directory), its run and its name.
pub(super) fn file(root: &Path, cwd: &Path, given: &str) -> Result<(PathBuf, String, String)> {
    let path = [root.join(given), cwd.join(given)]
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| KbError::Refused(format!("no receipt file {given}")))?;
    let parts: Vec<String> = path
        .components()
        .rev()
        .take(3)
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    match parts.as_slice() {
        [name, dir, run] if dir == receipt::DIR => Ok((path.clone(), run.clone(), name.clone())),
        _ => Err(KbError::Refused(format!(
            "{given} is not runs/<run>/{}/<receipt>.json",
            receipt::DIR
        ))),
    }
}

/// The Git directory of the receipt's repository: `--repo`, else the KB's
/// repository map or search roots, else the repository here when its name
/// matches.
fn repository(
    ws: &Workspace,
    git: &GitExecutable<'_>,
    r: &Receipt,
    repo: Option<&Path>,
    cwd: &Path,
) -> Result<PathBuf> {
    if repo.is_none()
        && let Some(found) = repos::resolve_in(Some(ws), &r.repo, None)
    {
        return Ok(found);
    }
    match subject::locate(ws, git, repo, cwd, None)? {
        Some(s) if repo.is_some() || s.name == r.repo => Ok(s.git_dir),
        _ => Err(KbError::Refused(format!(
            "repository {} is not local: pass --repo DIR, or map it with the KB's repository map",
            r.repo
        ))),
    }
}

pub(super) fn verify(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    contain: &crate::gate::contain::Contain,
    given: &str,
    repo: Option<&Path>,
    now: i64,
) -> Result<Output> {
    if given.contains(&format!("/{}/", super::checklist::cover::DIR)) {
        return cover_row(ws, tool, request, given, now);
    }
    let (path, run, name) = file(&ws.root, &request.cwd, given)?;
    let text = crate::files::text(&path)?;
    let r = receipt::parse(&text, &run, &name)
        .and_then(|r| {
            let run_dir = path.parent().and_then(Path::parent).unwrap_or(&ws.root);
            let stem = name.trim_end_matches(".json");
            super::retain::intact(run_dir, stem, &r.retained).map(|()| r)
        })
        .map_err(|why| KbError::Refused(format!("invalid receipt {given}: {why}")))?;
    let git = tool.admit()?;
    let git_dir = repository(ws, &git, &r, repo, &request.cwd)?;
    let stem = name.trim_end_matches(".json");
    let shown = path
        .strip_prefix(&ws.root)
        .map_or_else(|_| path.display().to_string(), |p| p.display().to_string());
    let moved = record_moved(ws, tool, &r, now);
    let how = super::contain::decide(contain, r.cover.as_ref(), &r.gate)?;
    let starting = (how, contain);
    let (status, mut text, flag) = check(ws, &git, &git_dir, &r, (&run, stem), (now, starting))?;
    let (status, flag) = match (moved, status) {
        (Some(note), "agree") => {
            text.push_str(&format!("; {note}"));
            ("inconclusive", Some("unverifiable"))
        }
        (Some(note), _) => {
            text.push_str(&format!("; {note}"));
            (status, flag)
        }
        (None, _) => (status, flag),
    };
    let mut answer = Answer::default();
    answer.rows.push(Row {
        kind: "verify",
        id: stem.to_owned(),
        status: Some(status.into()),
        text,
        path: Some(shown),
        line: Some(1),
        flags: flag.iter().map(|f| (*f).to_owned()).collect(),
        ..Row::default()
    });
    if let Some(name) = flag {
        answer.counts.push((name, 1));
    }
    answer.notes.push(
        "re-run in a temporary worktree at the recorded commit; nothing was written to the KB"
            .into(),
    );
    let session = Session::open(ws, Some(tool), false, now)?;
    let frame = super::frame(request, "gate-verify", vec![stem.to_owned()]);
    session.emit(&answer, &frame)
}

/// For a receipt about a record (#295): what changed about the record since,
/// when it did. The re-run is about the same record ID (`WRITFOLD_RECORD`)
/// and its bytes now, so a receipt for earlier bytes cannot agree.
fn record_moved(ws: &Workspace, tool: &GitTool, r: &Receipt, now: i64) -> Option<String> {
    let about = r.record.as_ref()?;
    let now_about = Session::open(ws, Some(tool), false, now)
        .map_err(|e| e.to_string())
        .and_then(|session| {
            super::record::read(&session, &about.id)
                .map(|(_, a)| a)
                .map_err(|e| e.to_string())
        });
    match now_about {
        Ok(a) if a.digest == about.digest => None,
        Ok(a) => Some(format!(
            "record {} is {} now, not {} as in the receipt, so the re-run is about other bytes",
            about.id,
            a.shown(),
            about.shown()
        )),
        Err(why) => Some(format!(
            "record {} cannot be read now ({why}), so the re-run is about other bytes",
            about.id
        )),
    }
}

/// A cover row is a judgement with evidence, not a command: nothing can
/// re-run it. `gate status` re-grounds its evidence on every read.
fn cover_row(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    given: &str,
    now: i64,
) -> Result<Output> {
    if ![ws.root.join(given), request.cwd.join(given)]
        .iter()
        .any(|p| p.is_file())
    {
        return Err(KbError::Refused(format!("no cover row file {given}")));
    }
    let stem = given
        .rsplit('/')
        .next()
        .unwrap_or(given)
        .trim_end_matches(".json");
    let mut answer = Answer::default();
    answer.rows.push(Row {
        kind: "verify",
        id: stem.to_owned(),
        status: Some("unverifiable".into()),
        text: "a cover row is a judgement with cited evidence, not a command; gate status re-grounds its evidence".into(),
        path: Some(given.to_owned()),
        line: Some(1),
        flags: vec!["unverifiable".into()],
        ..Row::default()
    });
    answer.counts.push(("unverifiable", 1));
    let session = Session::open(ws, Some(tool), false, now)?;
    let frame = super::frame(request, "gate-verify", vec![stem.to_owned()]);
    session.emit(&answer, &frame)
}

type Checked = (&'static str, String, Option<&'static str>);

fn check(
    ws: &Workspace,
    git: &GitExecutable<'_>,
    git_dir: &Path,
    r: &Receipt,
    (run, stem): (&str, &str),
    (now, starting): (i64, Starting<'_>),
) -> Result<Checked> {
    let unverifiable = |why: String| Ok(("unverifiable", why, Some("unverifiable")));
    if r.class == super::def::RUN_RECORD {
        return unverifiable(
            "a run-record receipt judges the run's records, not a commit; gate status re-judges it"
                .into(),
        );
    }
    if r.dirty > 0 {
        return unverifiable(format!(
            "the receipt's subject had {} dirty in-scope paths; no commit reproduces it",
            r.dirty
        ));
    }
    let reads = KbRepository {
        git_dir,
        work_tree: None,
        programs: Programs::Off,
    };
    let Some(commit) = kb_commit(git, reads, &r.commit, budgets()?, &CANCELLED)? else {
        return unverifiable(format!("commit {} is not in this clone", r.commit));
    };
    let outcome =
        super::verify_tree::with_worktree(&std::env::temp_dir(), (git, git_dir), &commit, |tree| {
            rerun(ws, git, tree, r, (run, stem), (now, starting))
        });
    let (again, ended, ms, scope_same) = outcome?;
    let recorded = format!("recorded {} {}", r.outcome.name(), receipt::ended(r));
    let rerun = format!("re-run {} {ended} in {ms} ms", again.name());
    let at = format!("at {}@{}", r.repo, r.commit.get(..12).unwrap_or(&r.commit));
    let mut text = format!("{recorded}; {rerun} {at}");
    let other = subject::form_why(r.form, "the receipt's", "run the gate again");
    if let Some(why) = &other {
        text = format!("{text}; {why}");
    } else if !scope_same {
        text.push_str("; the commit's in-scope content differs from the receipt's");
    }
    Ok(match (r.outcome, again) {
        (Outcome::Unknown, _) | (_, Outcome::Unknown) => {
            ("inconclusive", text, Some("unverifiable"))
        }
        // Another form's digest cannot be compared with this one's.
        _ if other.is_some() => ("inconclusive", text, Some("unverifiable")),
        (a, b) if a == b && scope_same => ("agree", text, None),
        _ => ("disagree", text, Some("disagree")),
    })
}

/// How the rerun starts, and what the door that asked gives it.
type Starting<'a> = (super::contain::How, &'a super::contain::Contain);

/// The sandbox's guard, when the receipt's command runs contained.
fn guard_of<'a>(
    ws: &'a Workspace,
    r: &'a Receipt,
    (how, asked): Starting<'a>,
) -> Option<super::contain::Guard<'a>> {
    match (how, r.cover.as_ref()) {
        (super::contain::How::Contained { network }, Some(cover)) => Some(super::contain::Guard {
            kb: &ws.root,
            tools: &asked.tools,
            cover,
            network,
            stop: asked.stop.as_deref(),
            submodules: Vec::new(),
        }),
        _ => None,
    }
}

fn rerun(
    ws: &Workspace,
    git: &GitExecutable<'_>,
    tree: &Path,
    r: &Receipt,
    (run, stem): (&str, &str),
    (now, starting): (i64, Starting<'_>),
) -> Result<(Outcome, String, u64, bool)> {
    let linked = crate::workspace::find_repo(tree)?
        .ok_or_else(|| KbError::Refused("the verification worktree is not a work tree".into()))?;
    let kb_runs_prefix = subject::runs_prefix_of(ws, &linked);
    let at = subject::Subject {
        top: linked.work_tree,
        git_dir: linked.git_dir,
        name: r.repo.clone(),
        kb_runs_prefix,
    };
    let patterns: Vec<&str> = r.patterns.iter().map(String::as_str).collect();
    let wanted = |p: &str| at.matches(&patterns, p);
    let mut before = subject::snapshot(git, &at, &wanted)?;
    before.attach(git, ws, patterns.iter().copied());
    let scoped = before.scoped(&patterns);
    let compact: String = time::stamp(now)
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let local = super::run::local_dir(ws, run, &format!("{stem}.verify-{compact}"))
        .ok_or_else(|| KbError::Refused("gates need a KB under Git".into()))?;
    let artifacts = local.join("artifacts");
    std::fs::create_dir_all(&artifacts)?;
    // `{gate}` is the definition's directory: in the verification worktree
    // for a repository definition (as of the recorded commit), in the KB
    // for a KB definition (as it stands now).
    let gate_dir = match r.origin.as_str() {
        "repo" => tree.join(super::def::DIR),
        _ => ws.root.join(super::def::DIR),
    };
    let places = super::places::Places {
        gate: &gate_dir,
        artifacts: Some(&artifacts),
        candidate: None,
        source: None,
        // The base commit the receipt recorded, not today's resolution.
        base: r.base.as_ref().map(|b| b.commit.as_str()),
        record: r.record.as_ref().map(|a| a.id.as_str()),
        kb: (r.origin != "repo").then_some(ws.root.as_path()),
        run: (r.origin != "repo").then_some(r.run.as_str()),
    };
    let guard = guard_of(ws, r, starting).map(|g| g.holding(before.submodules()));
    let e = exec::execute(
        &r.gate,
        &r.argv,
        &r.workdir,
        r.timeout_seconds,
        tree,
        (&places, guard.as_ref()),
    );
    std::fs::write(local.join("stdout.tail"), &e.stdout.bytes)?;
    std::fs::write(local.join("stderr.tail"), &e.stderr.bytes)?;
    let mut after = subject::snapshot(git, &at, &wanted)?;
    after.attach(git, ws, patterns.iter().copied());
    let after = after.scoped(&patterns);
    // Judged again under the list the receipt recorded, never today's.
    let answered = writfold_core::gate::answered(e.ending, &r.unknown_exit);
    let outcome = writfold_core::gate::outcome(e.ending, after != scoped, answered);
    let ended = match (e.exit_code, e.timed_out, &e.error) {
        (Some(code), _, _) => format!("exit={code}"),
        (_, true, _) => "timeout".into(),
        (_, _, Some(_)) => "error".into(),
        _ => "signal".into(),
    };
    Ok((outcome, ended, e.duration_ms, scoped.digest == r.scope))
}

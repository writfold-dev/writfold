//! A file a shell call wrote where a write rule applies (#748, RFC
//! 2026-12-19-shell-written-files). An edit tool's write is shown to the
//! hook and judged before it; a write a shell call makes is not. The
//! `pre-tool-use` site takes the tree's state before a shell call it lets
//! through ([`before`], [`tree`]); the site that reports the call's end
//! (`post-tool-use`, `post-tool-use-failure`) takes it again and judges
//! each file that changed ([`end`], [`account`]). The report never refuses
//! and reverts nothing: the write is judged as the audit effect, which
//! passes (`guard::effect`). Each state is taken within a deadline; a call
//! with no state before, or none after, is reported `unknown`
//! (`"paths": null`), never clean. Which files are owed a report, and
//! what the two states can say, are the proved kernels
//! [`writfold_core::guard::after::owed`] and
//! [`writfold_core::guard::after::found`]. File IO, git and matching,
//! tested.
pub mod account;
pub mod native;
pub mod read;
mod stops;
pub mod tree;

use super::matched::{Call, Loaded};
use super::require::Who;
use super::rules::Rule;
use super::{event, ledger, log, paths};
use crate::workspace::Workspace;
use account::{About, Written};
use serde_json::{Map, Value};
use std::io::{Read as _, Seek as _};
use std::path::{Path, PathBuf};
use writfold_core::guard::Fact;
use writfold_core::guard::after::{found, owed};
use writfold_core::guard::require::Looked;
use writfold_runtime::git::reads::{self, Reads};

/// The default deadline for taking one state, in milliseconds
/// (`WRITFOLD_HOOK_DEADLINE_MS` overrides it, as for the other sites).
const WITHIN_MS: u64 = 2_000;

fn text<'a>(input: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    input.get(key).and_then(Value::as_str)
}

/// Run `f` in a thread the hook abandons at the deadline.
fn within<T: Send + 'static>(f: impl FnOnce() -> Option<T> + Send + 'static) -> Option<T> {
    let (slot, worker) = super::deadline::Slot::<(), Option<T>>::pair(());
    let limit = crate::hook::site::deadline(WITHIN_MS);
    let ends = Some(reads::abandoned(limit));
    writfold_runtime::threads::spawn(move || {
        let _reads = Reads::until(ends);
        let value = f();
        if !worker.decide(value) {
            worker.stop();
        }
    });
    match slot.wait_timeout(limit) {
        Some(super::deadline::Settled::Decided(value)) => value,
        _ => None,
    }
}

/// The distinct repositories the places are in, in order.
pub(crate) fn tops(places: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for top in places.iter().filter_map(|p| tree::top_of(p)) {
        if !out.contains(&top) && out.len() < tree::REPOS {
            out.push(top);
        }
    }
    out
}

pub fn ledger_len(ws: &Workspace, session: &str) -> u64 {
    ledger::path(ws, session)
        .and_then(|p| std::fs::metadata(p).ok())
        .map_or(0, |m| m.len())
}

/// `pre-tool-use`, once the call is let through: take the tree's state
/// where a write rule has `paths`, keyed by the host's call ID. Best
/// effort: a state that is not taken makes the end's report `unknown`.
pub fn before(ws: &Workspace, input: &Map<String, Value>, cwd: &Path, now: i64) {
    let (Some(session), Some(call)) = (text(input, "session_id"), text(input, "tool_use_id"))
    else {
        return;
    };
    if !event::is_shell(input) {
        return;
    }
    let call_read = Call::read(input, cwd, None);
    let places = call_read.places();
    let Some(loaded) = Loaded::find(&ws.root, &places, now) else {
        return;
    };
    let Some(file) = tree::path(ws, session, call).filter(|_| loaded.takes_tree(&places)) else {
        return;
    };
    let roots = tops(&places);
    let Some(repos) = within(move || tree::take(&roots)) else {
        return;
    };
    let state = tree::State {
        ledger: ledger_len(ws, session),
        repos,
    };
    // A state that cannot be kept is a call reported `unknown` later.
    #[expect(
        clippy::let_underscore_must_use,
        reason = "best effort; a lost state is reported as unknown"
    )]
    let _ = tree::store(&file, &state, &crate::time::stamp(now));
}

/// The edit of `abs` by the actor of `input`, as a write rule judges one.
pub(super) fn edit_of(input: &Map<String, Value>, abs: &Path, top: &Path) -> Map<String, Value> {
    let mut m = Map::new();
    for key in [
        "session_id",
        "agent_id",
        "agent_type",
        super::require::REPORTS,
    ] {
        if let Some(v) = input.get(key) {
            m.insert(key.to_owned(), v.clone());
        }
    }
    m.insert("cwd".into(), Value::from(top.display().to_string()));
    m.insert(
        "tool_name".into(),
        Value::from(text(input, "tool_name").unwrap_or("")),
    );
    m.insert(
        "tool_input".into(),
        serde_json::json!({"file_path": abs.display().to_string()}),
    );
    m.insert(event::KIND.into(), event::Kind::FileWrite.name().into());
    m
}

/// The files the session's ledger gained since `from` that an edit tool
/// wrote (a `file.write` line without `found`): judged at their own call.
fn covered(ws: &Workspace, session: &str, from: u64, cwd: &Path) -> Vec<PathBuf> {
    let Some(mut f) = ledger::path(ws, session).and_then(|p| crate::files::open(p).ok()) else {
        return Vec::new();
    };
    let mut body = String::new();
    let read = f
        .seek(std::io::SeekFrom::Start(from))
        .and_then(|_| f.take(ledger::CAP).read_to_string(&mut body));
    if read.is_err() {
        return Vec::new();
    }
    (body.lines())
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["kind"] == "file.write" && v["found"].is_null())
        .filter_map(|v| {
            v["subject"]
                .as_str()
                .map(|s| paths::absolute(cwd, Path::new(s)))
        })
        .collect()
}

/// The write rules that take `abs` as an edit by the actor of `input`.
pub(crate) fn rules_for<'r>(
    loaded: &'r Loaded,
    input: &Map<String, Value>,
    (abs, top): (&Path, &Path),
) -> Vec<&'r Rule> {
    let edit = edit_of(input, abs, top);
    super::matched::groups(loaded, &Call::read(&edit, top, None))
        .into_iter()
        .flat_map(|g| g.rules)
        .collect()
}

/// One changed file and the rules that take it.
pub(crate) struct Change<'r> {
    pub(crate) abs: PathBuf,
    pub(crate) path: String,
    pub(crate) repo: String,
    pub(crate) rules: Vec<&'r Rule>,
}

/// The files that changed between the two states, with the write rules
/// that take each as an edit by the actor of `input`.
fn changes<'r>(
    loaded: &'r Loaded,
    input: &Map<String, Value>,
    (before, after): (&tree::State, &[tree::Repo]),
) -> Vec<Change<'r>> {
    let mut out = Vec::new();
    for (was, now) in before.repos.iter().zip(after) {
        let name = was
            .top
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        for rel in tree::changed(was, now) {
            let abs = was.top.join(&rel);
            let edit = edit_of(input, &abs, &was.top);
            let rules: Vec<&Rule> =
                super::matched::groups(loaded, &Call::read(&edit, &was.top, None))
                    .into_iter()
                    .flat_map(|g| g.rules)
                    .collect();
            out.push(Change {
                abs,
                path: rel,
                repo: name.clone(),
                rules,
            });
        }
    }
    out
}

/// The rules that judged files, each with the files it takes among
/// `files`, in order of first mention.
fn takes<'r>(changes: &[Change<'r>], files: &[usize]) -> Vec<(&'r Rule, Vec<String>)> {
    let mut out: Vec<(&Rule, Vec<String>)> = Vec::new();
    for &i in files {
        for rule in &changes[i].rules {
            match out.iter_mut().find(|(r, _)| r.id == rule.id) {
                Some((_, paths)) => paths.push(changes[i].path.clone()),
                None => out.push((rule, vec![changes[i].path.clone()])),
            }
        }
    }
    out
}

fn keep(ws: &Workspace, entries: &[Value]) {
    if let Some(path) = log::path(ws) {
        // A log that cannot be written changes nothing; the report is
        // still on stderr.
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best effort; the report is also on stderr"
        )]
        let _ = log::append(&path, entries);
    }
}

/// The end of a shell call (`post-tool-use` or `post-tool-use-failure`):
/// take the tree's state again, report the files that changed under a
/// write rule and were not judged, and remove the call's state. The
/// stderr to add; empty when nothing is owed. Ledger lines first, then
/// log entries, then the state is removed.
pub fn end(ws: &Workspace, input: &Map<String, Value>, cwd: &Path, now: i64) -> String {
    if !event::is_shell(input) {
        return String::new();
    }
    let session = text(input, "session_id").unwrap_or("");
    let call = text(input, "tool_use_id").unwrap_or("");
    let file = tree::path(ws, session, call);
    let state = file.as_deref().and_then(tree::load);
    let mut places = vec![cwd.to_path_buf()];
    places.extend((state.iter().flat_map(|s| &s.repos)).map(|r| r.top.clone()));
    let said = match Loaded::find(&ws.root, &places, now) {
        Some(loaded) if loaded.takes_tree(&places) => {
            report(ws, input, (&loaded, state.as_ref()), (cwd, now))
        }
        _ => String::new(),
    };
    if let Some(file) = file {
        // The state is removed last: a crash before leaves it for `kb check`.
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a state that stays is found by kb check"
        )]
        let _ = std::fs::remove_file(file);
    }
    said
}

fn report(
    ws: &Workspace,
    input: &Map<String, Value>,
    (loaded, state): (&Loaded, Option<&tree::State>),
    (cwd, now): (&Path, i64),
) -> String {
    let who = Who::of(input);
    let about = About {
        session: text(input, "session_id").unwrap_or(""),
        call: text(input, "tool_use_id").unwrap_or(""),
        tool: text(input, "tool_name").unwrap_or(""),
        who: &who,
        via: (ledger::HOOK, "hook"),
    };
    let roots: Vec<PathBuf> = (state.iter().flat_map(|s| &s.repos))
        .map(|r| r.top.clone())
        .collect();
    let after = state.and_then(|_| within(move || tree::take(&roots)));
    let looked = |has: bool| if has { Looked::Read } else { Looked::No };
    let after_looked = match (state, &after) {
        (Some(_), None) => Looked::Failed,
        (_, a) => looked(a.is_some()),
    };
    let (Some(state), Some(after)) = (state, after) else {
        let why = match state {
            None => "no tree state was taken before the call",
            Some(_) => "the tree could not be read after the call",
        };
        return unknown(ws, &about, (cwd, now), (loaded, why));
    };
    let changes = changes(loaded, input, (state, &after));
    let scope = (loaded, input);
    settle(
        ws,
        &about,
        now,
        (&changes, state.ledger, cwd),
        (scope, after_looked),
    )
    .unwrap_or_default()
}

/// Which of the changed files are owed a report, given the ledger since
/// `from`, and the report: `None` when nothing is owed. Both hosts end here.
fn settle(
    ws: &Workspace,
    about: &About<'_>,
    now: i64,
    (changes, from, cwd): (&[Change<'_>], u64, &Path),
    ((loaded, input), after): ((&Loaded, &Map<String, Value>), Looked),
) -> Option<String> {
    let taken: Vec<bool> = changes.iter().map(|c| !c.rules.is_empty()).collect();
    let wrote = covered(ws, about.session, from, cwd);
    let judged: Vec<bool> = changes.iter().map(|c| wrote.contains(&c.abs)).collect();
    stops::written(ws, (loaded, input, about), (changes, &judged), now);
    let files = owed(&taken, &judged);
    match found(Looked::Read, after, files.len()) {
        Fact::Met => Some(reported(ws, about, now, (changes, &files, cwd))),
        _ => None,
    }
}

pub(crate) fn unknown(
    ws: &Workspace,
    about: &About<'_>,
    (cwd, now): (&Path, i64),
    (loaded, why): (&Loaded, &str),
) -> String {
    stops::unknown(ws, (loaded, about), (cwd, now));
    let rules = loaded.writes();
    if rules.is_empty() {
        return String::new();
    }
    keep(ws, &account::unknown_entries(ws, about, now, &rules));
    account::unknown_note(&rules, why)
}

fn reported(
    ws: &Workspace,
    about: &About<'_>,
    now: i64,
    (changes, files, cwd): (&[Change<'_>], &[usize], &Path),
) -> String {
    let judged = account::judge(ws, (cwd, now), about.who, takes(changes, files));
    let written: Vec<Written<'_>> = files
        .iter()
        .map(|&i| Written {
            abs: &changes[i].abs,
            path: &changes[i].path,
            repo: &changes[i].repo,
        })
        .collect();
    if let Some(path) = ledger::path(ws, about.session) {
        for line in account::lines(about, now, &written) {
            // A ledger line that cannot be written is a write the report
            // still has in the log and on stderr.
            #[expect(
                clippy::let_underscore_must_use,
                reason = "best effort; the log and stderr still carry the report"
            )]
            let _ = ledger::append(&path, &line);
        }
    }
    keep(ws, &account::entries(ws, about, now, &judged));
    account::notes(&judged)
}

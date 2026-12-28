//! `session-start`: what a session begins with, all model-free and read
//! from local files and refs.
//!
//! Parts, in the order they are shown:
//!
//! 1. **Behind remote** ([`super::remote`]): one line when the KB's branch
//!    lags its upstream as last fetched; one Git spawn, no fetch.
//! 2. **Brief** (`brief`, budget [`BRIEF_BUDGET`] tokens), as before.
//!    Then **named here** ([`super::named`]): records the working
//!    branch's ticket-shaped words, the current run's task or the
//!    repository's name resolve to exactly; at most five rows.
//! 3. **Stale citations** ([`stale_line`]): one line counting the
//!    non-fresh verdicts `writfold kb stale` last cached, when there are
//!    any, and one line naming each declared checker not on `PATH`
//!    ([`crate::stale::checker::absent_line`]); no repository is read and
//!    nothing is spawned.
//! 4. **Current run** (`resume --packet`, budget [`RESUME_BUDGET`]), when
//!    the current-run pointer is set: the run's handover packet, with its
//!    `packet=complete|partial` word and its `unread` row (#123).
//! 5. **Plan position** ([`super::position`]): the current step and what
//!    it owes, from `plan status`, when the current run has a plan.
//! 6. **Inbox** ([`super::inbox`]): drafts, pending proposals and runs left
//!    without an evaluation.
//!
//! The whole stays within [`CONTEXT_LIMIT`] characters. When it would not,
//! parts are kept whole in the reverse of [`DROP_ORDER`] while they fit
//! ([`writfold_core::packet::cut`], proved: the longest prefix within the
//! budget), the first that does not is cut at a line with a marker, and
//! the rest are left out: the named records go first, then the brief, the
//! run, the inbox, the stale citations line, the behind-remote line, and
//! the plan position, the one required part, last. A last line then says
//! what was cut and whether a required part was
//! ([`writfold_core::packet::required_omitted`], #123).
//!
//! After a compaction (`source` = `"compact"`) only the plan position is
//! injected again: the earlier context was summarised, not dropped, so the
//! brief is not sent twice, but the exact step and its owed gates are the
//! part a summary is most likely to blur.
use super::{HookOutput, inbox, named, position, remote, state, verb, verb_within};
use crate::Verb;
use crate::error::KbError;
use crate::index::busy;
use crate::plan::PlanVerb;
use crate::workspace::Workspace;
use serde_json::json;
use std::path::Path;
use writfold_runtime::git::GitError;
use writfold_runtime::git::reads;
use writfold_runtime::process::ProcessError;

/// The most characters `session-start` injects.
pub const CONTEXT_LIMIT: usize = 9000;
/// Token budgets of the verbs `session-start` runs.
pub const BRIEF_BUDGET: usize = 1200;
pub const RESUME_BUDGET: usize = 500;
pub const PLAN_BUDGET: usize = 600;

/// The parts, in display order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Behind,
    Brief,
    Named,
    Stale,
    Run,
    Plan,
    Inbox,
    /// The text generated from the flows (#721), required with the plan.
    Flow,
}

/// Which part is cut first when the whole is over the limit.
pub const DROP_ORDER: [Part; 8] = [
    Part::Named,
    Part::Brief,
    Part::Run,
    Part::Inbox,
    Part::Stale,
    Part::Behind,
    Part::Flow,
    Part::Plan,
];

/// The parts that must reach the session: the last of [`DROP_ORDER`].
pub const REQUIRED: [Part; 2] = [Part::Plan, Part::Flow];

/// Characters kept back for the line that says what was cut.
const NOTE_ROOM: usize = 240;

/// Fit the parts (in display order) within `limit` characters ([`layout`]).
pub fn fit(parts: &[(Part, String)], limit: usize) -> String {
    let (kept, note) = layout(parts, limit);
    kept.concat() + note.as_deref().unwrap_or_default()
}

/// What [`fit`] keeps of each part, in the order of `parts`, and the line
/// saying what was cut. The parts in survival order (the reverse of
/// [`DROP_ORDER`], so the required part first) are kept whole as far as
/// [`writfold_core::packet::cut`] takes them; the first that does not fit
/// is cut at a line when more than 120 characters are left; the rest are
/// left out. When anything is cut, `NOTE_ROOM` characters are kept back
/// for the note, so the whole stays within `limit`.
fn layout(parts: &[(Part, String)], limit: usize) -> (Vec<String>, Option<String>) {
    let order: Vec<usize> = (DROP_ORDER.iter().rev())
        .filter_map(|part| parts.iter().position(|(p, _)| p == part))
        .collect();
    let text = |i: usize| parts.get(i).map_or("", |(_, t)| t.as_str());
    let costs: Vec<usize> = order.iter().map(|&i| text(i).chars().count()).collect();
    let total = costs.iter().fold(0usize, |a, c| a.saturating_add(*c));
    let budget = if total <= limit {
        limit
    } else {
        limit.saturating_sub(NOTE_ROOM)
    };
    let whole = writfold_core::packet::cut(&costs, budget);
    let mut kept: Vec<String> = vec![String::new(); parts.len()];
    let mut left = budget;
    let (mut cut, mut out) = (Vec::new(), Vec::new());
    for (rank, &i) in order.iter().enumerate() {
        let name =
            format!("{:?}", parts.get(i).map(|(p, _)| *p).unwrap_or(Part::Named)).to_lowercase();
        let slot = kept.get_mut(i);
        if rank < whole {
            if let Some(slot) = slot {
                *slot = text(i).to_owned();
            }
            left = left.saturating_sub(costs.get(rank).copied().unwrap_or(0));
        } else if rank == whole && left > 120 {
            if let Some(slot) = slot {
                *slot = super::cap(text(i), left);
            }
            cut.push(name);
        } else {
            out.push(name);
        }
    }
    if whole >= order.len() {
        return (kept, None);
    }
    let required = order
        .iter()
        .filter(|&&i| parts.get(i).is_some_and(|(p, _)| REQUIRED.contains(p)))
        .count();
    let missing = writfold_core::packet::required_omitted(whole, required);
    let mut note = format!("\n[session start cut to {limit} characters:");
    if !cut.is_empty() {
        note.push_str(&format!(" cut at a line: {};", cut.join(", ")));
    }
    if !out.is_empty() {
        note.push_str(&format!(" left out: {};", out.join(", ")));
    }
    let flow = parts.iter().any(|(p, _)| *p == Part::Flow);
    note.push_str(match (required, missing, flow) {
        (0, _, _) => " run the verbs named above for the rest]\n",
        (_, 0, false) => " the plan position is whole]\n",
        (_, 0, true) => " the plan position and the flow text are whole]\n",
        (_, _, false) => " the plan position was cut; run writfold kb plan status]\n",
        _ => " the plan position or the flow text was cut; run writfold kb plan status and writfold kb flow show]\n",
    });
    (kept, Some(note))
}

/// Add the inbox to `parts`. It lists what the injected `resume` text does
/// not contain, so it is decided from the run part as [`fit`] keeps it.
/// A longer inbox can only shorten that part, and so only add to the
/// inbox; this repeats until the run part kept no longer changes. It ends:
/// each further round keeps strictly less of the run part.
fn with_inbox(parts: Vec<(Part, String)>, root: &Path, local: &Path) -> Vec<(Part, String)> {
    let run_at = parts.iter().position(|(p, _)| *p == Part::Run);
    let mut resume = run_at.map_or_else(String::new, |i| parts[i].1.clone());
    loop {
        let block = inbox::block(root, local, &resume);
        let mut trial = parts.clone();
        if !block.is_empty() {
            trial.push((Part::Inbox, block));
        }
        let shown = run_at
            .and_then(|i| layout(&trial, CONTEXT_LIMIT).0.get(i).cloned())
            .unwrap_or_default();
        if shown == resume {
            return trial;
        }
        resume = shown;
    }
}

/// The plan position block of the current run, if it has a plan. Keep the
/// trailer: the summary row need not fit within `PLAN_BUDGET`.
fn plan_block(
    ws: &Workspace,
    cwd: &Path,
    now: i64,
    run: &str,
    header: &str,
) -> Result<Option<String>, KbError> {
    let status = Verb::Plan(PlanVerb::Status {
        gates: false,
        run: Some(run.to_owned()),
        repo: None,
    });
    let text = verb(ws, cwd, now, status, PLAN_BUDGET)?;
    Ok(text.and_then(|text| position::block(&text, run, header)))
}

pub fn session_start(
    ws: &Workspace,
    cwd: &Path,
    now: i64,
    source: Option<&str>,
) -> Result<HookOutput, String> {
    let local = state(ws).ok();
    let current = crate::declared::applies::current_in(ws);
    let parts = if source == Some("compact") {
        let run = current.as_deref().ok_or("no current run to re-inject")?;
        let header = "Plan position after compaction (`writfold kb plan status`; `writfold kb resume` has the rest)";
        let block = match plan_block(ws, cwd, now, run, header) {
            Ok(Some(block)) => block.trim_start().to_owned(),
            // Not read is not the same as not there.
            Err(error) if late(&error) => format!("{NO_PLAN}\n"),
            Ok(None) | Err(_) => return Err("no plan to re-inject".into()),
        };
        vec![(Part::Plan, block)]
    } else {
        startup(ws, cwd, now, local.as_deref(), current.as_deref())
    };
    let context = fit(&parts, CONTEXT_LIMIT);
    if context.is_empty() {
        return Err("no brief, run, plan or inbox to inject".into());
    }
    let out = json!({"hookSpecificOutput": {
        "hookEventName": "SessionStart",
        "additionalContext": context,
    }});
    Ok(HookOutput {
        stdout: format!("{out}\n"),
        stderr: String::new(),
    })
}

/// The start parts, and one line when the previous session on this clone
/// left a hole in the hook census (#716), joined to the clone's status
/// part: a part kind is kept once.
fn startup(
    ws: &Workspace,
    cwd: &Path,
    now: i64,
    local: Option<&Path>,
    current: Option<&str>,
) -> Vec<(Part, String)> {
    let mut parts = startup_parts(ws, cwd, now, local, current);
    if let Some(line) = crate::guard::census::previous(ws, ws.seat.session.as_deref(), now) {
        match parts.iter_mut().find(|(p, _)| *p == Part::Behind) {
            Some((_, text)) => text.push_str(&line),
            None => parts.insert(0, (Part::Behind, line.trim_start().to_owned() + "\n")),
        }
    }
    parts
}

fn startup_parts(
    ws: &Workspace,
    cwd: &Path,
    now: i64,
    local: Option<&Path>,
    current: Option<&str>,
) -> Vec<(Part, String)> {
    let mut parts = Vec::new();
    remote::clone_parts(&mut parts, ws, now);
    let flow = crate::guard::flow_text::show(ws, cwd, None);
    if !flow.is_empty() {
        parts.push((
            Part::Flow,
            format!("Flows in force (`writfold kb flow show`):\n{flow}"),
        ));
    }
    let brief = Verb::Brief {
        project: None,
        all: false,
    };
    // The brief is the first read of the index and may refresh it: past
    // the deadline, only what needs no index is injected (#69).
    let Ok(brief) = verb_within(ws, cwd, now, (brief, BRIEF_BUDGET), brief_wait()) else {
        // Which of Git and the index was slow is not known here: a Git that
        // does not answer is ended before this wait is, and fails the brief.
        say(&mut parts, Part::Stale, &format!("\n{NOT_IN_TIME}\n"));
        if current.is_some() {
            say(&mut parts, Part::Run, &format!("\n{NO_RUN}\n"));
        }
        if let Some(local) = local {
            parts = with_inbox(parts, &ws.root, local);
        }
        return trimmed(parts);
    };
    // An index that is busy, being built or not built yet keeps every
    // verb here out: each would wait as long again, past the hook's own
    // timeout, so the run and its plan are not asked.
    let busy = matches!(&brief, Err(error) if busy::unread(error));
    match brief {
        Ok(Some(found)) => parts.push((Part::Brief, format!("Writfold KB brief (`writfold kb brief`). Rows end in their source; a ! flag marks a row whose source is not fresh.\n{found}"))),
        Err(error) if busy::unread(&error) => {
            parts.push((Part::Brief, unread_brief(&error, current)));
        }
        Err(error) if late(&error) => say(&mut parts, Part::Brief, &format!("\n{NO_BRIEF}\n")),
        Ok(None) | Err(_) => {}
    }
    if let Some(block) = named::block(ws, cwd, current) {
        parts.push((Part::Named, block));
    }
    let absent = crate::stale::checker::absent_line(&ws.root);
    let broken = super::broken::here(ws, cwd);
    let broken = (!broken.is_empty()).then(|| format!("\n{broken}"));
    // `resume` carries the no-policy line when a run is current; a hook that
    // could read nothing else stays silent.
    let top = crate::defs::files::enclosing(&ws.root, cwd);
    let none = (current.is_none()
        && !parts.is_empty()
        && !crate::gate::policy::configured(&ws.root, top.as_deref()))
    .then(|| format!("\n{}\n", crate::gate::policy::NONE_CONFIGURED));
    let lines: Vec<String> = stale_line(ws, now)
        .into_iter()
        .chain(absent)
        .chain(broken)
        .chain(none)
        .collect();
    if !lines.is_empty() {
        parts.push((Part::Stale, lines.concat()));
    }
    if let Some(run) = current.filter(|_| !busy) {
        run_parts(&mut parts, ws, cwd, now, run);
    }
    if let Some(local) = local {
        parts = with_inbox(parts, &ws.root, local);
    }
    trimmed(parts)
}

/// The current run and where its plan stands.
fn run_parts(parts: &mut Vec<(Part, String)>, ws: &Workspace, cwd: &Path, now: i64, run: &str) {
    // With no time left for Git the run is not asked: each of its reads
    // would fail, and the lines would read as if there were nothing.
    if reads::over() {
        say(parts, Part::Run, &format!("\n{NO_RUN}\n"));
        return;
    }
    let resume = Verb::Packet {
        run: Some(run.to_owned()),
    };
    let packet = verb(ws, cwd, now, resume, RESUME_BUDGET);
    // A read cut at the instant leaves a line, not a gap.
    let mut cut = packet.as_ref().is_err_and(late);
    if let Ok(Some(found)) = packet {
        parts.push((
            Part::Run,
            format!("\nCurrent run (`writfold kb resume --packet`):\n{found}"),
        ));
    }
    let header = "Plan position (`writfold kb plan status`)";
    match plan_block(ws, cwd, now, run, header) {
        Ok(Some(block)) => parts.push((Part::Plan, block)),
        Ok(None) => {}
        Err(error) => cut |= late(&error),
    }
    if cut {
        say(parts, Part::Run, &format!("\n{NO_RUN}\n"));
    }
}

/// The line in place of a brief that an index kept out: busy, being
/// built, or not built yet (a hook builds none).
fn unread_brief(error: &KbError, run: Option<&str>) -> String {
    let (what, also) = match run {
        Some(_) => ("brief, current run and plan", " and `writfold kb resume`"),
        None => ("brief", ""),
    };
    format!(
        "Writfold KB {what}: not read, {}: `writfold kb brief`{also} to look\n",
        busy::why(error)
    )
}

/// Without a brief the first part must not open with a blank line.
fn trimmed(mut parts: Vec<(Part, String)>) -> Vec<(Part, String)> {
    if let Some((_, first)) = parts.first_mut() {
        *first = first.trim_start_matches('\n').to_owned();
    }
    parts
}

/// The line past the deadline (#69). It names the command that reads
/// the brief, and builds the index when there is none: a hook builds
/// none, and `index rebuild` run by each of many agents would build as
/// many times (#1226).
pub const NOT_IN_TIME: &str = "the brief was not read in time: run writfold kb brief";

/// How long session start waits for the brief: 20 s, below the plugin's
/// 30 s hook timeout; `WRITFOLD_HOOK_DEADLINE_MS` overrides it.
fn deadline() -> std::time::Duration {
    super::site::deadline(20_000)
}

/// By when every read of Git that session start made has ended: three
/// quarters of its deadline, which leaves a slow KB most of it and the
/// hook the rest to say what was not read.
pub(super) fn git_time() -> std::time::Duration {
    let whole = deadline();
    let quarter = whole.checked_div(4);
    (quarter.and_then(|quarter| quarter.checked_mul(3))).unwrap_or(whole)
}

/// What Git did not give in time, each as session start says it.
const NO_BRIEF: &str =
    "Git did not answer in time, so the brief was not read: run writfold kb brief";
const NO_RUN: &str = "Time was up, so the current run and plan were not read: `writfold kb resume` and `writfold kb plan status` have them";
const NO_PLAN: &str =
    "Git did not answer in time, so the plan position was not read: run `writfold kb plan status`";

/// Whether `error` is a read of Git that ran out of its time.
pub(super) fn late(error: &KbError) -> bool {
    matches!(
        error,
        KbError::Git(GitError::Process(ProcessError::Deadline))
    )
}

/// How long the brief is waited for: what is left of the hook's own
/// deadline, counted from its start, so that a slow KB does not pass the
/// plugin's timeout and lose all of it. The reads of Git have their
/// instant from the same start.
fn brief_wait() -> std::time::Duration {
    let whole = deadline();
    reads::end()
        .and_then(|end| end.checked_add(whole.saturating_sub(git_time())))
        .map_or(whole, |end| {
            end.saturating_duration_since(std::time::Instant::now())
        })
}

/// Add `line` to the part of its kind: [`fit`] keeps one of each.
pub(super) fn say(parts: &mut Vec<(Part, String)>, part: Part, line: &str) {
    match parts.iter_mut().find(|(p, _)| *p == part) {
        Some((_, text)) => text.push_str(line),
        None => parts.push((part, line.to_owned())),
    }
}

/// `Citations: 4 changed, 2 gone as of the last writfold kb stale; …`:
/// the non-fresh verdicts readers show, worst first, for citations the
/// index holds: this machine's cached verdicts, or a committed check
/// receipt's where that is newer and usable, as the gates see them
/// ([`crate::stale::effective`], #35). `None` when all are fresh or never
/// checked, or there is no index file (a KB outside Git). An index that is
/// busy, being built or unreadable is one line saying so. Starts no
/// checker.
pub fn stale_line(ws: &Workspace, now: i64) -> Option<String> {
    crate::index::peek(ws.repo.as_ref()?)
        .and_then(|conn| match conn {
            Some(conn) => counted(ws, &conn, now),
            None => Ok(None),
        })
        .unwrap_or_else(|error| {
            Some(format!(
                "\nCitations: not looked at, {}: `writfold kb stale --cached` to look\n",
                busy::why(&error)
            ))
        })
}

fn counted(
    ws: &Workspace,
    conn: &rusqlite::Connection,
    now: i64,
) -> Result<Option<String>, KbError> {
    let mut paths: Vec<String> = conn
        .prepare("SELECT DISTINCT path FROM citations WHERE illustrative = 0 ORDER BY path")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    paths.dedup();
    let view = crate::stale::effective::View::load(&ws.root);
    if let Some(first) = view.faults.first() {
        return Ok(Some(format!("\nCitations: could not be read: {first}\n")));
    }
    let mut tally: std::collections::BTreeMap<String, i64> = std::collections::BTreeMap::new();
    let mut recorded = 0usize;
    for path in &paths {
        for cite in crate::stale::effective::cites(conn, path)? {
            if let Some(shown) = view.shown(conn, now, &cite)?
                && shown.verdict != "fresh"
            {
                recorded += usize::from(shown.recorded.is_some());
                *tally.entry(shown.verdict).or_default() += 1;
            }
        }
    }
    let mut counts: Vec<(String, i64)> = tally.into_iter().collect();
    if counts.is_empty() {
        return Ok(None);
    }
    counts.sort_by_key(|(verdict, _)| (crate::verbs::stale::severity(verdict), verdict.clone()));
    let said: Vec<String> = counts
        .iter()
        .map(|(verdict, n)| match verdict.as_str() {
            "marked" => format!("{n} marked stale"),
            _ => format!("{n} {verdict}"),
        })
        .collect();
    let from = (recorded > 0).then(|| format!(" ({recorded} read from committed check receipts)"));
    Ok(Some(format!(
        "\nCitations: {}{} as of the last `writfold kb stale`\n",
        said.join(", "),
        from.unwrap_or_default()
    )))
}

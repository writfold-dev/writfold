//! `writfold kb check [<project>|<path>]`: one command over the checks that
//! already exist. It runs `stale` (citations, for the scope given),
//! `index check`, `gate status` for the current run when there is one,
//! the plan's status when a plan exists ([`plan`]), `lint` over the
//! definition files, and the guard rule files when any apply
//! ([`guards`]), and prints one
//! `check` row per area carrying that verb's own trailer. The exit code is
//! the worst of theirs (1 error, then 3 refused, then 2, then 0). Nothing
//! is written but the scratch files of `index check`. The entries of the
//! trigram index are compared by `index verify` only, and a `trigram-index`
//! row says so (#1209).
use crate::emit::Answers as _;
use crate::emit::{Answer, Frame, More, Output, Row};
use crate::error::Result;
use crate::gate::GateVerb;
use crate::session::Session;
use crate::workspace::look::SharedLook;
use crate::workspace::{GitTool, Workspace};
use crate::{Request, Verb, runs};

/// One composed check: its area, the command a person would run, and the
/// verb's output (or error) when it ran.
pub struct Part {
    pub area: &'static str,
    pub command: String,
    /// `None`: skipped, with the reason.
    pub outcome: Option<(String, u8)>,
    pub skipped: Option<String>,
    /// Extra flags for its row (the plan's merge disorder).
    pub flags: Vec<String>,
    /// The checkers its run did not start (#1280).
    pub notes: Vec<String>,
}

/// Run every part, then answer at the KB's snapshot.
pub fn execute(ws: &Workspace, request: &Request, scope: Option<&str>, now: i64) -> Result<Output> {
    let mut parts = parts(ws, request, scope);
    let tool = match &ws.repo {
        Some(_) => Some(GitTool::locate()?),
        None => None,
    };
    let session = Session::open(ws, tool.as_ref(), false, now)?;
    parts.insert(2, trigram(&session)?);
    let worst = parts
        .iter()
        .filter_map(|p| p.outcome.as_ref().map(|(_, code)| *code))
        .max_by_key(|code| severity(*code))
        .unwrap_or(0);
    let ran = parts.iter().filter(|p| p.outcome.is_some()).count();
    let not_clean = parts
        .iter()
        .filter(|p| p.outcome.as_ref().is_some_and(|(_, c)| *c != 0))
        .count();
    // A checker that was not started is named here too (#1280).
    let notes = parts.iter().flat_map(|p| p.notes.clone()).collect();
    let answer = Answer {
        notes,
        counts: vec![("checks", ran), ("not_clean", not_clean)],
        rows: parts.iter().map(row).collect(),
        ..Answer::default()
    };
    let frame = Frame {
        verb: "check".into(),
        args: scope.map(str::to_owned).into_iter().collect(),
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    let mut output = session.emit(&answer, &frame)?;
    if severity(worst) > severity(output.exit) {
        output.exit = worst;
    }
    Ok(output)
}

/// What `index check` leaves out, on a row of its own: never counted as a
/// check that ran, and never under a clean one.
fn trigram(session: &Session<'_>) -> Result<Part> {
    Ok(Part {
        area: "trigram-index",
        command: "writfold kb index verify".into(),
        outcome: None,
        skipped: Some(crate::verbs::index::unchecked_trigram(&session.conn)?),
        flags: Vec::new(),
        notes: Vec::new(),
    })
}

/// `stale`, `index check`, the current run's `gate status`, the plan.
fn parts(ws: &Workspace, request: &Request, scope: Option<&str>) -> Vec<Part> {
    let stale = Verb::Stale {
        scope: scope.map(str::to_owned),
        offline: false,
        cached: false,
    };
    let mut parts = vec![
        sub((request, &ws.look), "stale", stale_command(scope), stale),
        sub(
            (request, &ws.look),
            "index",
            "writfold kb index check".into(),
            Verb::IndexCheck,
        ),
    ];
    let current = runs::current_in(ws);
    parts.push(match current {
        Some(run) => sub(
            (request, &ws.look),
            "gates",
            format!("writfold kb gate status --run {run}"),
            Verb::Gate(GateVerb::Status {
                run: Some(run),
                repo: None,
            }),
        ),
        None => Part {
            area: "gates",
            command: "writfold kb gate status".into(),
            outcome: None,
            skipped: Some("no current run".into()),
            flags: Vec::new(),
            notes: Vec::new(),
        },
    });
    parts.extend(plan(ws, request));
    let lint = Verb::Lint {
        paths: Vec::new(),
        repo: None,
        deny_warnings: false,
        records: false,
        rename: None,
    };
    parts.push(sub(
        (request, &ws.look),
        "definitions",
        "writfold kb lint".into(),
        lint,
    ));
    // The vocabulary (#276), only where one is declared: a KB without
    // one reads as before.
    if crate::vocab::load(&ws.root).is_some() {
        let verb = Verb::Vocab {
            check: true,
            rule: None,
        };
        let command = "writfold kb vocab check".into();
        parts.push(sub((request, &ws.look), "vocabulary", command, verb));
    }
    parts.push(sub(
        (request, &ws.look),
        "use",
        "writfold kb policy --use".into(),
        Verb::Policy(crate::PolicyVerb::Use),
    ));
    parts.extend(guards(ws, request));
    parts.extend(unseen(ws));
    parts.extend(census(ws, request.now.unwrap_or_else(crate::time::now)));
    // Project asset catalogs (#86), only where one is declared or a
    // managed record exists: a KB without them reads as before.
    if crate::catalog::configured(&ws.root) {
        let verb = Verb::Catalog(crate::catalog::CatalogVerb::Check { name: None });
        parts.push(sub(
            (request, &ws.look),
            "catalogs",
            "writfold kb catalog check".into(),
            verb,
        ));
    }
    parts
}

/// The guard rules' part: every rule file that applies here, and those
/// that do not parse (which the hook skips); `None` when there is none.
pub fn guards(ws: &Workspace, request: &Request) -> Option<Part> {
    let dirs = crate::guard::rules::dirs(&ws.root, &request.cwd);
    let (found, problems) = crate::guard::rules::read(&dirs);
    if found.is_empty() && problems.is_empty() {
        return None;
    }
    let (text, code, command) = match problems.len() {
        0 => (
            format!("{} guard rules parse", found.len()),
            0,
            String::new(),
        ),
        n => {
            let text = format!("{n} guard rule files do not parse and are skipped");
            (text, 2, "writfold kb lint".to_owned())
        }
    };
    Some(Part {
        area: "guards",
        command,
        outcome: Some((text, code)),
        skipped: None,
        flags: Vec::new(),
        notes: Vec::new(),
    })
}

/// The tools this session used that no guard hook saw (#477): a PreToolUse
/// matcher that leaves a tool out. `None` without a session or a mark.
pub fn unseen(ws: &Workspace) -> Option<Part> {
    let session = ws.seat.session.as_deref()?;
    let tools = crate::guard::seen::unseen(ws, session)?;
    let (text, code) = if tools.is_empty() {
        (
            "every tool the session used was shown to a guard hook".to_owned(),
            0,
        )
    } else {
        (format!("tools no guard hook saw: {}", tools.join(", ")), 2)
    };
    Some(Part {
        area: "hooks",
        command: "add them to the PreToolUse matcher in plugins/writfold/hooks/hooks.json".into(),
        outcome: Some((text, code)),
        skipped: None,
        flags: Vec::new(),
        notes: Vec::new(),
    })
}

/// The census (#716): each retained session's holes, exit 2, and a doubt
/// (exit 0) for a session of passed `pre` marks, a stop and no `post`.
pub fn census(ws: &Workspace, now: i64) -> Vec<Part> {
    let part = |text: String, code: u8, command: &str| Part {
        area: "hooks",
        command: command.into(),
        outcome: Some((text, code)),
        skipped: None,
        flags: Vec::new(),
        notes: Vec::new(),
    };
    let mut out: Vec<Part> = crate::guard::after::read::check(ws, now)
        .into_iter()
        .map(|(text, code)| {
            part(
                text,
                code,
                "judge the file a shell call wrote by hand, or name it in a write rule's paths",
            )
        })
        .collect();
    for (session, _) in crate::guard::census::sessions(ws, now) {
        if !session.holes.is_empty() {
            let next = "reinstall the plugin, or register the missing hook in plugins/writfold/hooks/hooks.json";
            out.push(part(crate::guard::census::line(&session), 2, next));
        } else if session.doubt {
            let text = format!(
                "session {}: calls were judged and a stop ran, but no PostToolUse mark: every call may have failed, or PostToolUse did not run",
                session.id
            );
            out.push(part(text, 0, ""));
        }
    }
    out
}

/// The plan's part: `plan status` of the current run when that run holds
/// a plan (a `plan/` directory of events), its row flagged with any merge
/// disorder ([`crate::plan::disorder`]); `None` otherwise.
pub fn plan(ws: &Workspace, request: &Request) -> Option<Part> {
    let run = runs::current_in(ws)?;
    let run_dir = runs::dir_of(&ws.root, &run);
    let events = ws.root.join(&run_dir).join(crate::plan::event::DIR);
    if events
        .symlink_metadata()
        .is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
    {
        return None;
    }
    let verb = Verb::Plan(crate::plan::PlanVerb::Status {
        gates: false,
        run: Some(run.clone()),
        repo: None,
    });
    let mut part = sub(
        (request, &ws.look),
        "plan",
        format!("writfold kb plan status --run {run}"),
        verb,
    );
    let graph = crate::plan::fold::read(&ws.root, &run_dir, &run);
    if let Err(error) = graph.resolved() {
        part.outcome = Some((error.to_string(), error.exit_code()));
        return Some(part);
    }
    let kinds = crate::plan::disorder::find(&graph).kinds();
    part.flags = kinds.into_iter().map(str::to_owned).collect();
    // The plan's trailer carries its policy word (policy spec 2.5).
    if part
        .outcome
        .as_ref()
        .is_some_and(|(t, _)| t.contains(" policy=moved"))
    {
        part.flags.push("policy-moved".into());
    }
    Some(part)
}

/// 0 best; then 2 (stale, partial, owed), 3 (refused), 1 (error) worst.
pub fn severity(code: u8) -> u8 {
    match code {
        0 => 0,
        2 => 1,
        3 => 2,
        _ => 3,
    }
}

fn stale_command(scope: Option<&str>) -> String {
    match scope {
        Some(scope) => format!("writfold kb stale {scope}"),
        None => "writfold kb stale".into(),
    }
}

/// Run one verb as its own invocation (plain text, default budget).
pub(crate) fn sub(
    (request, look): (&Request, &SharedLook),
    area: &'static str,
    command: String,
    verb: Verb,
) -> Part {
    let inner = Request {
        verb,
        cursor: None,
        json: false,
        budget: crate::DEFAULT_BUDGET,
        ..request.clone()
    };
    let mut notes = Vec::new();
    let outcome = match crate::run_seeing(&inner, look) {
        Ok(output) => {
            let named = output
                .text
                .lines()
                .filter_map(|line| line.strip_prefix("# note: "));
            let checkers = named.filter(|note| note.starts_with("writfold-check-"));
            notes.extend(checkers.map(str::to_owned));
            let trailer = output.text.lines().last().unwrap_or_default().to_owned();
            (trailer, output.exit)
        }
        Err(error) => (format!("{error}"), error.exit_code()),
    };
    Part {
        area,
        command,
        outcome: Some(outcome),
        skipped: None,
        flags: Vec::new(),
        notes,
    }
}

fn row(part: &Part) -> Row {
    let (status, text, flags) = match (&part.outcome, &part.skipped) {
        (Some((text, code)), _) => {
            let status = match code {
                0 => "clean",
                2 => "attention",
                3 => "refused",
                _ => "error",
            };
            let flags = if *code == 0 {
                Vec::new()
            } else {
                vec![status.to_owned()]
            };
            (status, text.clone(), flags)
        }
        (None, why) => ("skipped", why.clone().unwrap_or_default(), Vec::new()),
    };
    let mut row = Row {
        kind: "check",
        id: part.area.to_owned(),
        status: Some(status.into()),
        text,
        flags,
        ..Row::default()
    };
    row.flags.extend(part.flags.iter().cloned());
    if status != "clean" {
        row.more.push(More {
            label: "next",
            text: part.command.clone(),
            ..More::default()
        });
    }
    row
}

//! Read-only rule judgments for the current run, as if every rule matched.
use super::require::{self, Owed};
use super::rules::{self, Event, Rule};
use crate::emit::Answers as _;
use crate::emit::{Answer, Frame, More, Output, Row};
use crate::error::Result;
use crate::place::Place;
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use writfold_core::guard::{Decision, Fact, Mode, decide, nudge};

/// Project the hook's facts without running a hook, gate or checker.
pub fn execute(ws: &Workspace, request: &Place, now: i64) -> Result<Output> {
    let tool = match &ws.repo {
        Some(_) => Some(GitTool::locate()?),
        None => None,
    };
    let session = Session::open(ws, tool.as_ref(), false, now)?;
    let (found, problems) = rules::all(&ws.root, &request.cwd);
    let mut rules: Vec<Rule> = found.iter().map(|r| r.at(now)).collect();
    rules.sort_by(|a, b| a.id.cmp(&b.id));
    let mut answer = Answer::default();
    notes(&mut answer, &session, request);
    if rules.is_empty() && problems.is_empty() {
        answer.unknown = Some("no-guards");
        answer
            .notes
            .push("no guard rule files in .writfold/guards/".into());
    }
    let count = rules.len();
    if !rules.is_empty() {
        let refs: Vec<&Rule> = rules.iter().collect();
        let evaluated = require::evaluate(ws, &request.cwd, now, &refs);
        let silent = super::binding::silent(&ws.root);
        let stood = super::stop_read::standing(ws, &require::Who::seat(ws), &refs);
        answer
            .rows
            .extend(
                rules
                    .into_iter()
                    .zip(evaluated)
                    .zip(stood)
                    .map(|((rule, owed), st)| {
                        let whole = rule
                            .require
                            .iter()
                            .any(|q| matches!(q, rules::Require::Saw(_, _, rules::SawQual::Whole)));
                        unmeetable(row(rule, owed, &st), whole, &silent)
                    }),
            );
    }
    let invalid = problems.len();
    let holes = current_holes(ws, now);
    if let Some(text) = &holes {
        answer.notes.push(format!("!hole {text}"));
    }
    let mut report = writfold_sources::diag::Report::default();
    for problem in problems {
        let id = crate::defs::stem(&problem.path).to_owned();
        answer
            .rows
            .push(crate::defs::invalid_row("guard-rule", &id, &problem, None));
        report.extend(problem.report);
    }
    answer.report = Some(report);
    let unjudged = super::after::read::flag_rows(ws, &mut answer.rows);
    answer.counts = counts(&answer.rows, count, invalid);
    if unjudged > 0 {
        answer.counts.push(("unjudged-write", unjudged));
    }
    if holes.is_some() {
        answer.counts.push(("hole", 1));
    }
    let exit = if answer.counts.iter().skip(1).any(|(_, n)| *n > 0) {
        2
    } else {
        0
    };
    let frame = Frame {
        verb: "guard status".into(),
        args: vec![request.cwd.to_string_lossy().into_owned()],
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    let mut output = session.emit(&answer, &frame)?;
    // This verb's policy includes deny/ask/nudge and makes no-guards exit 0.
    output.exit = exit;
    Ok(output)
}

/// `guard status --ways` (#249): the table of ways past a guard; it reads
/// no KB record and decides nothing.
pub fn ways(json: bool) -> Output {
    let text = match json {
        true => format!("{}\n", super::ways::table_json()),
        false => super::ways::table_text(),
    };
    Output {
        text,
        exit: 0,
        report: None,
        shown: None,
        drawn: None,
    }
}

/// The current session's census holes (#716), worded; `None` when it has
/// none or no session is known.
fn current_holes(ws: &Workspace, now: i64) -> Option<String> {
    let id = ws.seat.session.as_deref()?;
    let (session, _) = super::census::sessions(ws, now)
        .into_iter()
        .find(|(s, _)| s.id == id)?;
    (!session.holes.is_empty()).then(|| super::census::line(&session))
}

fn notes(answer: &mut Answer, session: &Session<'_>, request: &Place) {
    let current = crate::declared::applies::current_known(session.ws, &session.ws.seat);
    answer.notes.push(format!(
        "judged for the current run {} in {} as if each rule had matched; a guard, not enforcement; nothing was run",
        current.as_ref().map_or("none", |(found, _)| &found.id),
        request.cwd.display(),
    ));
    if let Some((found, _)) = current {
        answer.notes.push(pointer_note(session, &found));
    }
    if session
        .ws
        .root
        .join(".writfold/deliveries/guard.toml")
        .exists()
    {
        answer.notes.push(
            "the delivery guard (.writfold/deliveries/guard.toml) is a separate mechanism and is not covered".into(),
        );
    }
}

/// Which pointer chose the current run, said for every level (#392, A6):
/// the clone's shared pointer is the case where the run may be another
/// session's, so that note names the way to attach this session elsewhere.
fn pointer_note(session: &Session<'_>, found: &crate::workspace::seat::Found) -> String {
    let seat = &session.ws.seat;
    let whose = match found.level {
        "session" => format!("session {}", seat.session.as_deref().unwrap_or_default()),
        "tree" => format!(
            "work tree {}",
            seat.tree
                .as_deref()
                .map_or_else(String::new, |t| t.display().to_string())
        ),
        _ => {
            return format!(
                "the current run comes from {}; if this session works in another run: writfold kb resume RUN --here (writfold kb runs --open lists them)",
                super::refusal::pointer(found.level)
            );
        }
    };
    format!(
        "the current run comes from the {} pointer ({whose}), read before the clone's shared pointer",
        found.level
    )
}

fn counts(rows: &[Row], rules: usize, invalid: usize) -> Vec<(&'static str, usize)> {
    let flagged = |flag: &str| {
        rows.iter()
            .filter(|r| r.flags.iter().any(|f| f == flag))
            .count()
    };
    let audit = rows
        .iter()
        .filter(|r| r.flags.iter().any(|f| f.starts_with("audit")))
        .filter(|r| {
            matches!(
                r.status.as_deref(),
                Some("would-deny" | "would-ask" | "would-block" | "would-nudge")
            )
        })
        .count();
    let mut counts = vec![
        ("rules", rules),
        ("deny", flagged("deny")),
        ("ask", flagged("ask")),
        ("nudge", flagged("nudge")),
        ("invalid", invalid),
    ];
    // Shown only when an audit rule would refuse, so other answers keep
    // their trailer.
    if audit > 0 {
        counts.push(("audit", audit));
    }
    counts
}

fn row(rule: Rule, owed: Option<Vec<Owed>>, st: &super::stop_read::Standing) -> Row {
    let (mut status, mut flag) = standing(&rule, owed.as_deref());
    if let super::stop_read::Standing::Left(_) = st {
        (status, flag) = ("not-in-scope", None);
    }
    let text = description(&rule);
    let mut flags: Vec<String> = match rule.mode {
        Mode::Audit => vec![match &rule.audit_until {
            Some(end) => format!("audit until {}", end.text),
            None => "audit".into(),
        }],
        Mode::Enforce => flag.into_iter().map(str::to_owned).collect(),
    };
    if let Some(day) = &rule.lapsed {
        flags.push(format!("lapsed {day}"));
    }
    let mut more: Vec<More> = owed
        .iter()
        .flatten()
        .filter(|o| o.fact != Fact::Met)
        .cloned()
        .map(|o| More {
            label: "owes",
            text: o.text,
            flags: if o.fact == Fact::Unknown {
                vec!["unknown".into()]
            } else {
                Vec::new()
            },
            ..More::default()
        })
        .collect();
    if status == "would-pass" {
        for w in owed.iter().flatten().flat_map(|o| &o.waived) {
            if !flags.iter().any(|f| f == "waived") {
                flags.push("waived".into());
            }
            more.push(More {
                label: "waived",
                text: format!("gate {}: {}", w.gate, w.text),
                path: Some(w.path.clone()),
                line: Some(1),
                ..More::default()
            });
        }
    }
    more.extend(scope_lines(st));
    if rule.mode == Mode::Audit {
        more.push(More {
            label: "mode",
            text: match rule.event {
                Event::PreToolUse => "audit: a matched call is let through and logged".into(),
                Event::Stop => {
                    "audit: judged and logged; the turn ends as if the rule were not there".into()
                }
            },
            ..More::default()
        });
    }
    Row {
        kind: "guard",
        id: rule.id,
        status: Some(status.into()),
        text,
        path: Some(rule.path),
        line: Some(1),
        flags,
        more,
        ..Row::default()
    }
}

/// What a scoped stop rule's standing says: why it is left out, what
/// brought it in, or what it was kept on (#754).
fn scope_lines(st: &super::stop_read::Standing) -> Vec<More> {
    use super::stop_read::Standing;
    let said = |label: &'static str, text: String| More {
        label,
        text,
        ..More::default()
    };
    match st {
        Standing::Left(why) => vec![said("scope", why.clone())],
        Standing::Judged {
            brought: Some(by), ..
        } => vec![said("scope", format!("brought in by: {by}"))],
        Standing::Judged { doubt: Some(d), .. } => {
            vec![said("scope", format!("kept on a doubt: {d}"))]
        }
        Standing::Judged { .. } => Vec::new(),
    }
}

/// A rule that requires a whole read while a binding in force reports no
/// extent is flagged (#371): there it takes its action on every call.
fn unmeetable(mut row: Row, whole: bool, silent: &[String]) -> Row {
    if whole && !silent.is_empty() {
        row.flags.push("unmeetable-here".into());
        row.more.push(More {
            label: "extent",
            text: format!(
                "{}; {}",
                super::binding::unmeetable(&row.id, silent),
                super::binding::UNMEETABLE_HELP
            ),
            ..More::default()
        });
    }
    row
}

fn standing(rule: &Rule, owed: Option<&[Owed]>) -> (&'static str, Option<&'static str>) {
    let Some(owed) = owed else {
        return ("not-here", None);
    };
    let facts: Vec<Fact> = owed.iter().map(|o| o.fact).collect();
    match rule.event {
        Event::PreToolUse => match decide(true, rule.action, &facts) {
            Decision::Pass => ("would-pass", None),
            Decision::Deny => ("would-deny", Some("deny")),
            Decision::Ask => ("would-ask", Some("ask")),
        },
        // A blocking stop rule counts with the nudges in the trailer.
        Event::Stop if rule.block.is_some() && nudge(false, false, &facts) => {
            ("would-block", Some("nudge"))
        }
        Event::Stop if nudge(false, false, &facts) => ("would-nudge", Some("nudge")),
        Event::Stop => ("quiet", None),
    }
}

fn description(rule: &Rule) -> String {
    let mut text = match rule.event {
        Event::PreToolUse => "pre-tool-use".to_owned(),
        Event::Stop => "stop".to_owned(),
    };
    for word in rule.commands.iter().flatten().chain(rule.tools.iter()) {
        text.push(' ');
        text.push_str(word);
    }
    for kind in &rule.kinds {
        text.push_str(" kind:");
        text.push_str(
            super::rule_kinds::WORDS
                .iter()
                .find(|(_, k)| k == kind)
                .map_or("?", |(w, _)| w),
        );
    }
    text.push_str(&rule.words.shown());
    text.push_str(" requires");
    for require in &rule.require {
        text.push(' ');
        text.push_str(&require.name());
    }
    text
}

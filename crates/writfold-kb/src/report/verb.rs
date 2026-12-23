//! `report draft` and `reports list|show|drop|sent`. Nothing here sends.
use super::record::{Kind, Record, Sighting, Source, state_word};
use super::redact::{Known, Redactor};
use super::store::Drafts;
use super::{about, find, fingerprint, known, posted, secret, settings};
use crate::emit::{Answer, Frame, More, Output, Row};
use crate::error::{KbError, Result};
use crate::session::Session;
use crate::workspace::{GitTool, Workspace};
use crate::{Request, proposal, time};
use writfold_core::native::report::State;

/// The most new drafts one session label may make.
pub const CAP: usize = 5;
const TITLE_CHARS: usize = 100;
const FIELD_CHARS: usize = 600;
const NAME_CHARS: usize = 60;

/// `report draft`, as given: nothing is redacted yet.
#[derive(Clone, Default)]
pub struct Draft {
    pub about: String,
    pub kind: String,
    pub title: String,
    pub expected: String,
    pub got: String,
    pub repro: Option<String>,
    pub model: Option<String>,
    pub harness: Option<String>,
    pub source: Option<String>,
    pub session: Option<String>,
    /// The login name and the home folder, read by the binary, to redact.
    pub login: Option<String>,
    pub home: Option<String>,
    /// The values that are secrets here, read by the binary
    /// ([`super::secret_values`], [`super::sign_in_values`]); compared, never
    /// stored.
    pub secrets: Vec<String>,
}

/// The text as given may hold what redaction takes out, so none of it is
/// shown.
impl std::fmt::Debug for Draft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Draft")
            .field("about", &self.about)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug)]
pub enum ReportVerb {
    Draft(Box<Draft>),
    List,
    /// `posted`: the body's bytes and nothing else.
    Show {
        id: String,
        posted: bool,
    },
    Drop {
        id: String,
    },
    Sent {
        id: String,
        issue: String,
    },
}

/// Answers one report verb.
pub fn execute(ws: &Workspace, request: &Request, verb: &ReportVerb, now: i64) -> Result<Output> {
    let state = proposal::state_of(ws).ok_or_else(|| {
        KbError::Refused(
            "reports need a KB under Git (the drafts live in its Git directory)".into(),
        )
    })?;
    let drafts = Drafts::new(&state);
    let tool = GitTool::locate()?;
    let session = Session::open(ws, Some(&tool), false, now)?;
    let mut answer = Answer::default();
    let (name, args) = match verb {
        ReportVerb::Draft(draft) => {
            drafting(&session, request, &drafts, draft, now, &mut answer)?;
            ("report-draft", Vec::new())
        }
        ReportVerb::List => {
            let all = drafts.all();
            answer.rows = all.iter().map(row).collect();
            if all.is_empty() {
                answer.notes.push("no report drafts".into());
            }
            answer.counts.push(("reports", all.len()));
            ("reports-list", Vec::new())
        }
        ReportVerb::Show { id, posted: true } => {
            let found = existing(&drafts, id)?;
            return Ok(raw(posted::body(&found, true)));
        }
        ReportVerb::Show { id, .. } => return Ok(raw(shown(&existing(&drafts, id)?))),
        ReportVerb::Drop { id } => {
            let _held = drafts.lock()?;
            let mut found = existing(&drafts, id)?;
            moved(&mut found, State::Dropped)?;
            drafts.save(&found)?;
            answer.rows.push(row(&found));
            answer.notes.push("dropped; nothing was sent".into());
            ("reports-drop", vec![id.clone()])
        }
        ReportVerb::Sent { id, issue } => {
            let _held = drafts.lock()?;
            let mut found = existing(&drafts, id)?;
            // The operator posted it by hand: opened for them, then sent.
            if found.state == State::Draft {
                moved(&mut found, State::Opened)?;
            }
            moved(&mut found, State::Sent)?;
            found.issue = Some(crate::write::one_line("ref", issue)?);
            drafts.save(&found)?;
            answer.rows.push(row(&found));
            answer
                .notes
                .push("recorded as your statement; Writfold saw no post".into());
            ("reports-sent", vec![id.clone()])
        }
    };
    let frame = Frame {
        verb: name.to_owned(),
        args,
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(&answer, &frame)
}

fn raw(text: String) -> Output {
    Output {
        text,
        exit: 0,
        report: None,
        shown: None,
        drawn: None,
    }
}

/// The title and body exactly as they would be posted, and how to post them.
fn shown(r: &Record) -> String {
    let title = posted::title(r);
    let mut out = format!(
        "report {} [{}] as it would be posted to {}\n\ntitle: {title}\n\n{}\n",
        r.id,
        state_word(r.state),
        posted::TRACKER,
        posted::body(r, true)
    );
    let next = match r.source {
        Source::Builtin => format!(
            "next: to post it yourself:\n  writfold kb reports show {} --posted | gh issue create --repo {} --label agent-report --title {} --body-file -\n  writfold kb reports sent {} --ref URL",
            r.id,
            posted::TRACKER,
            quoted(&title),
            r.id
        ),
        Source::Mcp => "next: not for Writfold's tracker; it belongs to the MCP server's author".into(),
        Source::Project => "next: not for Writfold's tracker; record it here: writfold kb propose ticket ID --title … --assets …".into(),
    };
    out.push_str(&next);
    out.push('\n');
    out
}

/// `text` as one word of a POSIX shell.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn existing(drafts: &Drafts, id: &str) -> Result<Record> {
    drafts
        .load(id)?
        .ok_or_else(|| KbError::Refused(format!("no report {id} (see `writfold kb reports`)")))
}

/// Moves a draft along `Calculus.Life.report`, or refuses.
fn moved(r: &mut Record, to: State) -> Result<()> {
    let listed = matches!(
        (r.state, to),
        (State::Draft, State::Opened | State::Dropped)
            | (State::Sending | State::Opened, State::Sent)
    );
    if !listed {
        return Err(KbError::Refused(format!(
            "report {} is {}; it cannot become {}",
            r.id,
            state_word(r.state),
            state_word(to)
        )));
    }
    r.state = to;
    Ok(())
}

fn row(r: &Record) -> Row {
    let last = r.seen.last();
    let replaced: Vec<String> = (r.replaced.iter())
        .map(|(what, n)| format!("{what}:{n}"))
        .collect();
    let replaced = match replaced.is_empty() {
        true => "none".to_owned(),
        false => replaced.join(","),
    };
    let mut field = format!(
        "seen={} session={} writfold={} replaced={replaced}",
        r.seen.len(),
        last.and_then(|s| s.session.as_deref()).unwrap_or("-"),
        last.map_or("-", |s| s.writfold.as_str()),
    );
    if let Some(issue) = &r.issue {
        field.push_str(&format!(" issue={issue}"));
    }
    Row {
        kind: "report",
        id: r.id.clone(),
        status: Some(state_word(r.state).to_owned()),
        text: format!("{} · {}: {}", r.about, r.kind.word(), r.title),
        flags: vec!["local".to_owned()],
        more: vec![More {
            label: "field",
            text: field,
            ..More::default()
        }],
        ..Row::default()
    }
}

/// A field as it may be stored: within its size, and with nothing a terminal
/// would draw differently from what will be posted.
fn fits(flag: &str, text: &str, max: usize, lines: bool) -> Result<()> {
    let hidden = |c: char| {
        (c.is_control() && !(lines && (c == '\n' || c == '\t')))
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    if text.chars().any(hidden) {
        return Err(KbError::Refused(format!(
            "--{flag} holds a control or invisible character; write it as text"
        )));
    }
    let n = text.chars().count();
    if n > max {
        return Err(KbError::Refused(format!(
            "--{flag} is {n} characters; at most {max}: shorten it (it is not cut)"
        )));
    }
    Ok(())
}

/// The name of a model or a harness: it stands in the body outside a fence,
/// so it is a plain token that redaction would leave as it is. A dated model
/// name is a long opaque ID by shape, so that one rule is not asked.
fn name(flag: &str, given: Option<&str>, or: &str, known: &Known) -> Result<String> {
    let text = given.unwrap_or(or);
    let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    fits(flag, text, NAME_CHARS, false)?;
    let private = [
        secret::secret,
        find::known,
        find::path,
        find::address,
        find::uuid,
        find::host,
    ]
    .iter()
    .any(|rule| rule(text, known).is_some());
    if text.is_empty() || !text.chars().all(plain) || private {
        return Err(KbError::Refused(format!(
            "--{flag} is a plain name: letters, digits, `.`, `_` and `-`, and nothing of this project"
        )));
    }
    Ok(text.to_owned())
}

/// The draft, redacted; its fingerprint is its ID.
fn made(draft: &Draft, known: &Known, now: i64) -> Result<Record> {
    let kind = Kind::of(&draft.kind)
        .ok_or_else(|| KbError::Usage("--kind is bug, refusal, friction or docs".into()))?;
    let source = Source::of(draft.source.as_deref().unwrap_or("builtin"))
        .ok_or_else(|| KbError::Usage("--source is builtin, mcp or project".into()))?;
    let repro = draft.repro.as_deref().unwrap_or_default();
    for (flag, text, max, lines) in [
        ("about", draft.about.as_str(), NAME_CHARS, false),
        ("title", &draft.title, TITLE_CHARS, false),
        ("expected", &draft.expected, FIELD_CHARS, true),
        ("got", &draft.got, FIELD_CHARS, true),
        ("repro", repro, FIELD_CHARS, true),
    ] {
        fits(flag, text, max, lines)?;
        if text.trim().is_empty() && flag != "repro" {
            return Err(KbError::Refused(format!("--{flag} is empty")));
        }
    }
    // A name Writfold does not declare goes into the title.
    let plain = |c: char| c.is_ascii_alphanumeric() || " ._-".contains(c);
    if !draft.about.chars().all(plain) {
        return Err(KbError::Refused(
            "--about is the name of a tool, a verb or a site: letters, digits, spaces, `.`, `_` and `-`".into(),
        ));
    }
    let (about, unknown) = about::resolve(&draft.about);
    let title = match unknown {
        Some(name) => format!("{name}: {}", draft.title),
        None => draft.title.clone(),
    };
    let mut redactor = Redactor::new(known);
    let mut clean = |text: &str| redactor.text(text.trim());
    let (title, expected) = (clean(&title), clean(&draft.expected));
    let (got, repro) = (clean(&draft.got), clean(repro));
    let replaced = (redactor.replaced().into_iter())
        .map(|(what, n)| (what.to_owned(), n))
        .collect();
    let writfold = env!("CARGO_PKG_VERSION").to_owned();
    Ok(Record {
        id: fingerprint(&about, kind.word(), &got),
        state: State::Draft,
        by: "agent".to_owned(),
        about,
        source,
        kind,
        title,
        expected,
        got,
        repro,
        harness: name("harness", draft.harness.as_deref(), "cli", known)?,
        model: name("model", draft.model.as_deref(), "unknown", known)?,
        platform: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        seen: vec![Sighting {
            session: draft.session.clone(),
            at: time::stamp(now),
            writfold,
        }],
        replaced,
        issue: None,
    })
}

/// Stores a new fault, or counts a sighting of one that has a draft.
fn drafting(
    session: &Session<'_>,
    request: &Request,
    drafts: &Drafts,
    draft: &Draft,
    now: i64,
    answer: &mut Answer,
) -> Result<()> {
    settings::drafting_allowed(&session.ws.root)?;
    let mut known = known::gather(session, &request.cwd, draft.home.as_deref())?;
    known.names.extend(draft.login.clone());
    known.home.clone_from(&draft.home);
    known.secrets.clone_from(&draft.secrets);
    let new = made(draft, &known, now)?;
    let _held = drafts.lock()?;
    let kept = match drafts.load(&new.id)? {
        Some(mut old) => {
            old.seen.extend(new.seen);
            drafts.save(&old)?;
            answer.notes.push(again(&old));
            old
        }
        None => {
            let label = draft.session.as_deref();
            let made = (drafts.all().iter())
                .filter(|r| r.seen.first().and_then(|s| s.session.as_deref()) == label)
                .count();
            if made >= CAP {
                return Err(KbError::Refused(format!(
                    "this session has drafted {CAP} reports, the most it may; tell the operator, who reads them with `writfold kb reports`"
                )));
            }
            drafts.save(&new)?;
            answer.notes.push(
                "drafted on this machine; nothing was sent, and Writfold never sends one from this verb"
                    .into(),
            );
            new
        }
    };
    let mut drafted = row(&kept);
    drafted.more.push(More {
        label: "next",
        text: format!(
            "the operator reads it: writfold kb reports show {}",
            kept.id
        ),
        ..More::default()
    });
    answer.rows.push(drafted);
    Ok(())
}

/// What became of a fault that already has a draft.
fn again(r: &Record) -> String {
    let issue = r.issue.as_deref().unwrap_or("an issue");
    let was = match r.state {
        State::Sent => format!("already sent as {issue}"),
        State::Known => format!("already on the tracker as {issue}"),
        State::Dropped => "already drafted, and dropped by the operator".to_owned(),
        State::Draft | State::Sending | State::Opened => "already drafted".to_owned(),
    };
    format!("{was}; counted, nothing was sent and no second draft was made")
}

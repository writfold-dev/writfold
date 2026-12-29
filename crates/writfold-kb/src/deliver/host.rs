//! The host's publish (#469): the harness sends a ready candidate's bytes
//! itself, through a route of `guard.toml`, so the model never supplies
//! the body. [`plan`] names the candidate and the route and asks the
//! delivery guard ([`writfold_core::delivery::guard`], proved by
//! `publish_needs_ready`) over that candidate alone, with its own payload
//! as the bytes: it passes only a candidate that is ready, live, of the
//! route's mode and not yet posted with exactly those bytes. [`publish`]
//! plans, lets the caller perform the effect with the planned bytes, and
//! then records the post the way `deliver posted` does. A route the host
//! cannot supply (a tool family, a positional file, a bundle) is refused. An
//! MCP tool route (`mcp__SERVER__TOOL` with `field=KEY`) is sent by the agent
//! through the operator's own server entry (#469).
use super::config;
use super::found::{self, Found};
use super::guarded::{self, Call, Read};
use super::route::Route;
use crate::deliver::DeliverVerb;
use crate::index::query;
use crate::place::Place;
use crate::session::Session;
use crate::workspace::{self, GitTool, seat};
use std::path::Path;
use writfold_core::delivery::Unread;

/// How the route takes the body.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Via {
    /// The flag's value is the text.
    Text,
    /// The flag's value is the path of a file holding the text.
    File,
    /// An MCP tool route: the text is the value of the input key `flag`.
    Field,
}

/// A publish that was judged and can be performed.
#[derive(Clone, Debug)]
pub struct Planned {
    pub run: String,
    pub candidate: String,
    /// The route's name: its command words.
    pub route: String,
    pub words: Vec<String>,
    pub flag: String,
    pub via: Via,
    /// The candidate's exact bytes: what is posted.
    pub payload: Vec<u8>,
}

impl Planned {
    /// The command line, the body being `body`: the text itself, or the
    /// path of the file the host wrote it to.
    pub fn argv(&self, body: &str) -> Vec<String> {
        let mut argv = self.words.clone();
        argv.push(self.flag.clone());
        argv.push(body.to_owned());
        argv
    }
}

/// What a publish did.
#[derive(Clone, Debug)]
pub struct Published {
    pub planned: Planned,
    /// What the performed effect said.
    pub said: String,
    /// The post record's path.
    pub record: String,
}

/// The first flag a route gives its body by, and how.
fn flag_of(route: &Route) -> Result<(String, Via), String> {
    if let Some(field) = &route.field
        && route.parts.is_empty()
        && route.words.len() == 1
        && route.words[0].starts_with("mcp__")
        && !route.words[0].contains('*')
        && route.body.is_empty()
        && route.file.is_empty()
    {
        return Ok((field.clone(), Via::Field));
    }
    if route.is_tool() || !route.parts.is_empty() {
        return Err(format!(
            "route {} is a bundle route, a tool family or a tool that is not an MCP tool (`mcp__SERVER__TOOL`): the host posts only a command route with one body or one named MCP tool",
            route.name()
        ));
    }
    if let Some(flag) = route.body.first() {
        return Ok((flag.clone(), Via::Text));
    }
    match route.file.first() {
        Some(flag) if !flag.starts_with('@') => Ok((flag.clone(), Via::File)),
        _ => Err(format!(
            "route {} names no body flag the host can supply (body= or file=FLAG)",
            route.name()
        )),
    }
}

fn candidate<'a>(found: &'a [Found], id: &str) -> Result<&'a Found, String> {
    let id = id.trim();
    let hits: Vec<&Found> = found
        .iter()
        .filter(|f| !id.is_empty() && f.c.id.ends_with(id))
        .collect();
    match hits.as_slice() {
        [one] => Ok(one),
        [] => Err(format!(
            "no delivery candidate {id} in the run; next: writfold kb deliver status"
        )),
        _ => Err(format!(
            "{id} names more than one candidate; give more of its id; next: writfold kb deliver status"
        )),
    }
}

/// Judge publishing candidate `id` through route `route` (its command
/// words) with the candidate's own bytes; `Err` is the refusal, naming
/// what to repair.
pub fn plan(
    kb: &Path,
    cwd: &Path,
    session: &str,
    (id, route): (&str, &str),
    (run, now): (Option<&str>, i64),
) -> Result<Planned, String> {
    let mut ws = workspace::discover(Some(kb), cwd).map_err(|e| e.to_string())?;
    ws.seat.session = crate::workspace::seat::session_id(Some(session));
    let guard = config::guard(&ws.root)
        .map_err(|e| e.to_string())?
        .ok_or("the KB has no .writfold/deliveries/guard.toml: no route to post through")?;
    let route = route.trim();
    let named = guard
        .routes
        .iter()
        .find(|r| r.name() == route)
        .ok_or_else(|| {
            let names: Vec<String> = guard.routes.iter().map(Route::name).collect();
            format!("no route {route:?}; the routes are: {}", names.join(", "))
        })?;
    let (flag, via) = flag_of(named)?;
    let tool = GitTool::locate().map_err(|e| e.to_string())?;
    let opened = Session::open(&ws, Some(&tool), false, now).map_err(|e| e.to_string())?;
    let run = match run {
        Some(run) => run.to_owned(),
        None => {
            crate::runs::found_at(&opened, cwd)
                .ok_or("no current KB run: start one")?
                .id
        }
    };
    let rec = query::record(&opened.conn, &run)
        .ok()
        .flatten()
        .ok_or("no current KB run: start one")?;
    let all = found::all(&opened, &rec);
    let held = candidate(&all, id)?;
    let payload = held
        .payload
        .clone()
        .ok_or_else(|| format!("candidate {} has no readable payload", held.c.id))?;
    let call = Call {
        name: route,
        mode: named.mode.as_deref(),
        file_flag: named.file.first().map(String::as_str),
        unread: Unread::Deny,
        spent_matches: false,
    };
    let read = Read::Bytes(payload.clone());
    if let Some(why) = guarded::decide(&ws.root, &run, std::slice::from_ref(held), &call, &read) {
        return Err(why);
    }
    Ok(Planned {
        run,
        candidate: held.c.id.clone(),
        route: route.to_owned(),
        words: named.words.clone(),
        flag,
        via,
        payload,
    })
}

/// Record that the host posted `planned`: `deliver posted`, by the host.
fn record(
    kb: &Path,
    cwd: &Path,
    session: &str,
    planned: &Planned,
    now: i64,
) -> Result<String, String> {
    let mut ws = workspace::discover(Some(kb), cwd).map_err(|e| e.to_string())?;
    ws.seat.session = seat::session_id(Some(session));
    let verb = DeliverVerb::Posted {
        candidate: Some(planned.candidate.clone()),
        reference: format!("host:{}", planned.route),
        by: "writfold-agent".into(),
        run: Some(planned.run.clone()),
        mode: None,
    };
    let place = Place {
        kb: Some(kb.to_path_buf()),
        cwd: cwd.to_path_buf(),
        budget: 1000,
        cursor: None,
        json: false,
        now: Some(now),
    };
    let out = crate::deliver::execute(&ws, &place, crate::write::no_probe, &verb, now)
        .map_err(|e| e.to_string())?;
    match out.exit {
        0 => Ok(out.text),
        _ => Err(out.text),
    }
}

/// Judge, perform and record. `perform` sends the planned bytes and says
/// what came of it; a failure there records no post. A post the route
/// made but whose record could not be written is reported as exactly
/// that, with the repair, never as an unposted candidate.
pub fn publish(
    kb: &Path,
    cwd: &Path,
    session: &str,
    named: (&str, &str),
    (run, now): (Option<&str>, i64),
    perform: &mut dyn FnMut(&Planned) -> Result<String, String>,
) -> Result<Published, String> {
    let planned = plan(kb, cwd, session, named, (run, now))?;
    let said = perform(&planned)?;
    match record(kb, cwd, session, &planned, now) {
        Ok(record) => Ok(Published {
            planned,
            said,
            record,
        }),
        Err(why) => Err(format!(
            "{} posted candidate {} but the post record was not written: {why}; next: writfold kb deliver posted {} --ref URL --by WHO",
            planned.route, planned.candidate, planned.candidate
        )),
    }
}

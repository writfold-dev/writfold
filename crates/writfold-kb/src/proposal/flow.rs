//! `propose flow <ID> --from FILE [--reason TEXT] [--run ID] [--session S] [--tracked|--local]`
//! (#1888, `FlowCalculus.proposal_changes_no_flow`):
//!
//! A reflection may propose a change to a flow (`.writfold/flows/<id>.toml`).
//! The proposal is validated as `writfold-flow/1` and queued in `proposals/`
//! (local or tracked) without touching the active flow file. Only an operator
//! may accept it ([`super::flow_accept`]).
use super::{CAP, Pending, Proposal, Saved, Store, Stores, inbox};
use crate::author::Stamp;
use crate::defs::Check;
use crate::emit::{Answer, More, Row};
use crate::error::{KbError, Result};
use crate::session::Session;
use crate::write::{Probe, atomic, is_slug};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};
use writfold_sources::defs::Dialect;

/// The proposal kind for a proposed flow change.
pub const KIND: &str = "flow";
/// Flow file schema validated before queuing and accepting.
pub const FLOW_SCHEMA: &str = "writfold-flow/1";
/// Active flow definitions directory, relative to the KB root.
pub const FLOW_DIR: &str = ".writfold/flows";

/// `propose flow <id> --from <file> [--reason <text>]`.
#[derive(Clone, Debug)]
pub struct ProposeFlow {
    pub flow: String,
    pub from: PathBuf,
    pub reason: Option<String>,
    pub session: Option<String>,
    pub run: Option<String>,
    pub store: Option<Store>,
}

/// Validate that `text` is a well-formed `writfold-flow/1` document with
/// `id == flow_id` and only flow tables (`[[step]]`, `[[before]]`, `[[stop]]`).
pub fn validate_flow_toml(flow_id: &str, text: &str, shown: &str) -> Result<()> {
    if !is_slug(flow_id) {
        return Err(KbError::Usage(format!(
            "{flow_id:?} is not a flow ID (expected a lower-case slug)"
        )));
    }
    let mut c = Check::read_in(shown, text, "a flow", Dialect::Rows);
    crate::defs::schema(&mut c, FLOW_SCHEMA);
    let id = c
        .need_text("id", &format!("id = \"{flow_id}\""))
        .filter(|id| c.named("id", id, flow_id));
    let mut tables_ok = true;
    for at in 0..c.doc.tables.len() {
        let name = c.doc.tables[at].name();
        let header = c.doc.tables[at].header;
        let is_row = c.doc.tables[at].row;
        if !(is_row && matches!(name.as_str(), "step" | "before" | "stop")) {
            c.error(
                "key.unknown",
                Some(header),
                format!(
                    "`[{name}]` is not a flow table: rows are [[step]], [[before]] and [[stop]]"
                ),
            );
            tables_ok = false;
        }
    }
    c.finish(id.filter(|_| tables_ok))
        .map(|_| ())
        .map_err(|r| KbError::Definition(Box::new(r)))
}

fn build_proposal(
    session: &Session<'_>,
    p: &ProposeFlow,
    cwd: &Path,
    now: i64,
) -> Result<(Proposal, String)> {
    if !is_slug(&p.flow) {
        return Err(KbError::Usage(format!(
            "{:?} is not a flow ID (expected a lower-case slug)",
            p.flow
        )));
    }
    if let Some(id) = &p.session
        && !crate::draft::valid_session(id)
    {
        return Err(KbError::Usage(format!("{id:?} is not a session ID")));
    }
    let source = cwd.join(&p.from);
    let content = crate::files::text(&source).map_err(|e| {
        KbError::Usage(format!(
            "cannot read proposed flow file {}: {e}",
            source.display()
        ))
    })?;
    let rel_path = format!("{FLOW_DIR}/{}.toml", p.flow);
    validate_flow_toml(&p.flow, &content, &rel_path)?;
    let active_file = session.ws.root.join(&rel_path);
    let base_digest = if active_file.is_file() {
        atomic::digest(&crate::files::bytes(&active_file)?)
    } else {
        "absent".to_owned()
    };
    let mut args = Map::new();
    args.insert("flow".into(), Value::String(p.flow.clone()));
    args.insert("path".into(), Value::String(rel_path.clone()));
    args.insert("content".into(), Value::String(content));
    args.insert("base_digest".into(), Value::String(base_digest));
    if let Some(reason) = p.reason.as_deref().map(str::trim).filter(|r| !r.is_empty()) {
        args.insert("reason".into(), Value::String(reason.to_owned()));
    }
    let run = super::verb::resolve_run(session, p.run.as_deref())?;
    let act_session = p
        .session
        .clone()
        .or_else(|| session.ws.seat.session.clone());
    let proposal = Proposal {
        id: super::digest(KIND, &args),
        kind: KIND.to_owned(),
        args,
        session: act_session,
        run,
        created: crate::time::stamp(now),
    };
    Ok((proposal, rel_path))
}

/// Queue a proposed flow change without altering `.writfold/flows/<id>.toml`.
pub(super) fn propose(
    session: &Session<'_>,
    stores: &Stores,
    p: &ProposeFlow,
    cwd: &Path,
    probe: Probe,
    now: i64,
) -> Result<Answer> {
    let (proposal, rel_path) = build_proposal(session, p, cwd, now)?;
    let store = p.store.unwrap_or(if stores.tracked_by_default() {
        Store::Tracked
    } else {
        Store::Local
    });
    let stamp = Stamp::for_workspace(session.ws);
    let already = match store {
        Store::Local => stores.holds(Store::Local, &proposal.id),
        Store::Tracked => {
            stores.holds_tracked_act(&proposal.id, proposal.session.as_deref(), &stamp)
        }
    };
    let mut answer = Answer::default();
    if already {
        if let Some(found) = stores.find(&proposal.id)? {
            answer.rows.push(row(&found));
        }
        answer
            .notes
            .push("the same flow change is already proposed; active flow unchanged".into());
        return Ok(answer);
    }
    let held = super::of_session(stores, proposal.session.as_deref());
    if held >= CAP && !stores.holds(store, &proposal.id) {
        let who = proposal.session.as_deref().unwrap_or("(no session)");
        return Err(KbError::Refused(format!(
            "session {who} already holds {held} pending proposals, the cap is {CAP}: accept or drop one first (`writfold kb proposals list`)"
        )));
    }
    let (saved, shown_file) =
        super::verb::write_queued(session, stores, store, &proposal, stamp, probe)?;
    if let Some(found) = stores.find(&proposal.id)? {
        answer.rows.push(row(&found));
    }
    let id = &proposal.id;
    answer.notes.push(match (saved, store) {
        (Saved::Existing, _) => {
            "the same flow change is already proposed; active flow unchanged".into()
        }
        (Saved::New, Store::Local) => format!(
            "proposed change to {rel_path} queued locally; active flow unchanged until an operator runs `writfold kb proposals accept {id}`"
        ),
        (Saved::New, Store::Tracked) => format!(
            "proposed change to {rel_path} queued at {}; active flow unchanged until an operator runs `writfold kb proposals accept {id}`",
            shown_file.display()
        ),
    });
    Ok(answer)
}

/// Summary line for `proposals list` and `proposals show`.
pub fn summary(args: &Map<String, Value>) -> String {
    let flow = args.get("flow").and_then(Value::as_str).unwrap_or_default();
    let reason = args
        .get("reason")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    match reason {
        Some(r) => format!("flow {flow}: {r}"),
        None => format!("flow {flow}"),
    }
}

/// Pending flow proposal row with target path, base digest, and reason.
pub(super) fn row(found: &Pending) -> Row {
    let mut r = inbox::row(found);
    let get = |k: &str| {
        found
            .proposal
            .args
            .get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    r.more.push(More {
        label: "target",
        text: get("path"),
        ..More::default()
    });
    r.more.push(More {
        label: "base",
        text: get("base_digest"),
        ..More::default()
    });
    let reason = get("reason");
    if !reason.is_empty() {
        r.more.push(More {
            label: "reason",
            text: reason,
            ..More::default()
        });
    }
    r
}

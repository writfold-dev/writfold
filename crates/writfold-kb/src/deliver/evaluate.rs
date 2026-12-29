//! `deliver check`: evaluate the candidate's built-in checks and its
//! mode's script gates against its current bytes and record one receipt
//! per check, all in one write (the same `Op::Create` receipts as before;
//! a script gate adds no write path).
use super::candidate::{self, Candidate};
use super::checks::{self, Evaluated};
use super::config::{self, ACCOUNTED, BOUND, CLAIMS, LENGTH, PARAGRAPHS, PROSE, REFERENCES, VALE};
use super::receipt::{self, Facts};
use crate::error::{KbError, Result};
use crate::index::query::Rec;
use crate::session::Session;
use crate::workspace::Workspace;
use crate::write::{Op, Probe, unique};
use crate::{runs, time};
use sha2::Digest;
use std::path::Path;

/// Run the checks (or the one named) of a candidate; returns its ID and
/// notes naming each receipt.
pub(super) fn run(
    session: &Session<'_>,
    rec: &Rec,
    want: &super::pick::Want<'_>,
    only: Option<&str>,
    state: &Path,
    probe: Probe,
) -> Result<(String, Vec<String>)> {
    let root = &session.ws.root;
    let cands = candidate::list(root, &runs::dir(rec), &rec.id);
    let c = super::pick::pick(session, rec, &cands, want)?;
    let m = c
        .manifest
        .as_ref()
        .map_err(|why| KbError::Refused(format!("candidate {}: {why}", c.id)))?;
    let bytes = c.bytes.as_ref().ok_or_else(|| {
        let missing = match c.parts.iter().find(|p| p.bytes.is_none()) {
            Some(p) => format!("no readable part {}", p.name),
            None => format!("no {}", candidate::PAYLOAD),
        };
        KbError::Refused(format!("candidate {} has {missing}", c.id))
    })?;
    let mode = config::mode(root, &m.mode)?;
    let deny = config::deny(root, &m.audience)?;
    let wanted: Vec<config::Obligation> = super::status::obligations(root, c)?
        .into_iter()
        .filter(|o| o.class != "attested")
        .filter(|o| only.is_none_or(|n| o.is(n)))
        .collect();
    if wanted.is_empty() {
        return Err(KbError::Refused(match only {
            Some(n) => format!("{n} is not a check of mode {} (see deliver status)", m.mode),
            None => format!("mode {} declares no checks", m.mode),
        }));
    }
    let now = session.now;
    let mut ops = Vec::new();
    let graph = binding(root, rec, m.invocation.is_some(), &wanted, &mut ops)?;
    let payload = super::render::render(bytes, &mode.rendering);
    let payload_path = match c.is_bundle() {
        true => c.payload_path(),
        false => write_payload(session.ws, c, &mode.rendering, &payload, (state, probe))?,
    };
    let mut notes = Vec::new();
    let filed = receipt::filed(root, &c.dir, &rec.id, &c.id);
    for ob in &wanted {
        let scope = scope(c, ob, &mode, (bytes, &payload))?;
        let context = (session, rec, graph.as_ref());
        let evaluated = evaluate(context, c, &scope, ob, (&mode, &deny), &payload_path)?;
        let path = format!(
            "{}/{}/{}-{}.json",
            c.dir,
            receipt::DIR,
            ob.name,
            unique(now, &ob.name)
        );
        notes.push(format!("recorded {path} ({})", evaluated.outcome.name()));
        let series: Vec<(&str, u64, Option<&[String]>, bool)> = filed
            .iter()
            .filter_map(|f| Some((f.name.as_str(), f.parsed.as_ref().ok()?)))
            .filter(|(_, r)| r.check == ob.name && r.candidate == c.id)
            .map(|(name, r)| {
                let same = r.definition == ob.digest && r.content == scope.content;
                (name, r.seq, r.saw.as_deref(), same)
            })
            .collect();
        let saw = crate::gate::saw::heads_about(&series, false);
        ops.push(Op::Create {
            path,
            bytes: receipt::bytes(&Facts {
                check: &ob.name,
                class: ob.class,
                definition: &ob.digest,
                run: &rec.id,
                candidate: &c.id,
                content: &scope.content,
                evaluated: &evaluated,
                seq: receipt::next_seq(&filed, &ob.name),
                saw: &saw,
                recorded: &time::stamp(now),
            }),
        });
    }
    crate::write::apply(session.ws, state, "deliver evaluate", &ops, probe)?;
    Ok((c.id.clone(), notes))
}

/// Only `invocation.bound` needs the step a report names. Resolve it
/// before rendering a payload and retain this epoch through publication.
fn binding(
    root: &Path,
    rec: &Rec,
    invoked: bool,
    wanted: &[config::Obligation],
    ops: &mut Vec<Op>,
) -> Result<Option<crate::plan::fold::Graph>> {
    if !invoked || !wanted.iter().any(|o| o.gate.is_none() && o.is(BOUND)) {
        return Ok(None);
    }
    let dir = runs::dir(rec);
    let graph = crate::plan::fold::read(root, &dir, &rec.id);
    graph.resolved()?;
    ops.push(crate::plan::recheck::epoch_guard(
        &dir,
        &rec.id,
        graph.tip.as_deref(),
    ));
    Ok(Some(graph))
}

/// What one obligation reads: the text it judges, the candidate's text it
/// reads citations from, where that text is filed and its digest (the
/// bytes the receipt is about). A part's check reads that part.
struct Scope {
    payload: String,
    source: String,
    path: String,
    content: String,
}

fn scope(
    c: &Candidate,
    ob: &config::Obligation,
    mode: &config::Mode,
    (bytes, payload): (&[u8], &[u8]),
) -> Result<Scope> {
    let lossy = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let Some(name) = &ob.part else {
        if c.is_bundle() && ob.gate.is_some() {
            return Err(KbError::Refused(format!(
                "{} is a script gate; a candidate with parts takes built-in checks and attested names only",
                ob.name
            )));
        }
        return Ok(Scope {
            payload: lossy(payload),
            source: lossy(bytes),
            path: c.payload_path(),
            content: c.digest(),
        });
    };
    let held = c
        .part(name)
        .and_then(|h| h.bytes.as_deref().map(|b| (h, b)))
        .ok_or_else(|| KbError::Refused(format!("candidate {} has no part {name}", c.id)))?;
    Ok(Scope {
        payload: lossy(&super::render::render(held.1, &mode.rendering)),
        source: lossy(held.1),
        path: super::parts::path(&c.dir, name),
        content: held.0.digest(),
    })
}

/// Write `payload.md` beside the candidate when the rendering is not
/// verbatim; returns the KB path of the file that holds the payload.
fn write_payload(
    ws: &Workspace,
    c: &Candidate,
    rendering: &str,
    payload: &[u8],
    (state, probe): (&Path, Probe),
) -> Result<String> {
    if rendering == super::render::VERBATIM {
        return Ok(c.payload_path());
    }
    let path = format!("{}/{}", c.dir, super::render::FILE);
    let op = match crate::files::bytes(ws.root.join(&path)) {
        Ok(old) if old == payload => return Ok(path),
        Ok(old) => Op::Replace {
            path: path.clone(),
            expected: crate::hex::hex(&sha2::Sha256::digest(&old)),
            bytes: payload.to_vec(),
        },
        Err(_) => Op::Create {
            path: path.clone(),
            bytes: payload.to_vec(),
        },
    };
    crate::write::apply(ws, state, "deliver evaluate", &[op], probe)?;
    Ok(path)
}

/// Evaluate one obligation: the payload for the paragraph bound, the deny
/// list and script gates; the candidate's own tokens for cited claims.
fn evaluate(
    (session, rec, graph): (&Session<'_>, &Rec, Option<&crate::plan::fold::Graph>),
    c: &Candidate,
    scope: &Scope,
    ob: &config::Obligation,
    (mode, deny): (&config::Mode, &config::Deny),
    payload_path: &str,
) -> Result<Evaluated> {
    if let Some(gate) = &ob.gate {
        return Ok(super::script::evaluate(
            &session.ws.root,
            c,
            gate,
            payload_path,
        ));
    }
    let (payload, source) = (scope.payload.as_str(), scope.source.as_str());
    let base = ob.name.split('@').next().unwrap_or(&ob.name);
    Ok(match base {
        PARAGRAPHS => checks::paragraphs(payload, mode),
        REFERENCES => checks::references(payload, deny),
        CLAIMS => checks::claims(session, source, &scope.path, mode.min_citations)?,
        ACCOUNTED => {
            let excuse = (mode.excuse.as_deref())
                .map(|g| crate::gate::checklist::blocks::Excuse::read(session, rec, g))
                .transpose()?;
            let tags = (mode.status_tags.as_slice(), excuse.as_ref());
            super::accounted::evaluate(session, source, &scope.path, tags)?
        }
        LENGTH => checks::length(payload, mode),
        BOUND => super::bound::evaluate(session, rec, c, mode.agent.as_deref(), graph),
        PROSE => match &mode.prose {
            Some(rules) => super::prose::evaluate(payload, rules),
            None => return Err(KbError::Refused(format!("{PROSE} needs a prose rule set"))),
        },
        VALE => match &mode.vale {
            Some(v) => super::vale::evaluate(&session.ws.root, payload, v),
            None => return Err(KbError::Refused(format!("{VALE} needs a Vale profile"))),
        },
        other => return Err(KbError::Refused(format!("{other} is not a built-in check"))),
    })
}

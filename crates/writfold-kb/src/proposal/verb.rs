//! `propose ticket|decision|link …` and `proposals list|show|accept|drop`.
use super::records::{ActRecord, Settlement, check_accept, check_drop};
use super::{CAP, Pending, Proposal, ProposalVerb, Propose, Saved, Store, Stores, codec, inbox};
use crate::author::Stamp;
use crate::author::policy::kb_policy;
use crate::emit::Answers as _;
use crate::emit::{Answer, Frame, More, Output};
use crate::error::{KbError, Result};
use crate::parse::cite::{locator, tokens};
use crate::place::Place;
use crate::session::Session;
use crate::stale::{self, Cite, Verdict};
use crate::workspace::{GitTool, Workspace};
use crate::write::{self, Op, Write};

/// Answer one proposal verb.
pub fn execute(
    ws: &Workspace,
    request: &Place,
    probe: crate::write::Probe,
    verb: &ProposalVerb,
    now: i64,
) -> Result<Output> {
    let stores = Stores::of(ws).ok_or_else(|| {
        KbError::Refused(
            "proposals need a KB under Git (the queue lives in its Git directory)".into(),
        )
    })?;
    let tool = GitTool::locate()?;
    if let ProposalVerb::Accept { id } = verb {
        return accept(ws, &tool, request, probe, &stores, id, now);
    }
    let session = Session::open(ws, Some(&tool), false, now)?;
    let mut answer = Answer::default();
    let (name, args) = match verb {
        ProposalVerb::Propose(p) => {
            answer = propose(&session, &stores, p, probe, now)?;
            ("propose", Vec::new())
        }
        ProposalVerb::Alias(p) => {
            answer = super::alias::propose(&session, &stores, p, probe)?;
            ("propose-alias", vec![p.target.clone(), p.phrase.clone()])
        }
        ProposalVerb::Flow(p) => {
            answer = super::flow::propose(&session, &stores, p, &request.cwd, probe, now)?;
            ("propose-flow", vec![p.flow.clone()])
        }
        ProposalVerb::List => {
            let all = stores.pending();
            answer.rows = all.iter().map(inbox::row).collect();
            if all.is_empty() {
                answer.notes.push("no pending proposals".into());
            }
            answer.counts.push(("proposals", all.len()));
            ("proposals-list", Vec::new())
        }
        ProposalVerb::Show { id } => {
            answer = show(&stores, id)?;
            ("proposals-show", vec![id.clone()])
        }
        ProposalVerb::Drop { id } => {
            answer = drop_one(&session, &stores, id, probe, now)?;
            ("proposals-drop", vec![id.clone()])
        }
        ProposalVerb::Accept { .. } => return Err(KbError::Usage("unreachable".into())),
    };
    let frame = frame(request, name, args);
    session.emit(&answer, &frame)
}

fn show(stores: &Stores, id: &str) -> Result<Answer> {
    let mut answer = Answer::default();
    if let Some(found) = stores.find(id)? {
        if found.proposal.kind == super::alias::KIND {
            answer.rows.push(super::alias::row(&found));
        } else if found.proposal.kind == super::flow::KIND {
            answer.rows.push(super::flow::row(&found));
        } else {
            let mut row = inbox::row(&found);
            row.more.push(More {
                label: "call",
                text: codec::command(&found.proposal.kind, &found.proposal.args),
                ..More::default()
            });
            answer.rows.push(row);
        }
        return Ok(answer);
    }
    if let Some(settled) = stores.find_settled(id)? {
        answer.rows.push(inbox::settled_row(&settled));
        return Ok(answer);
    }
    Err(KbError::Refused(format!(
        "no pending proposal {id} (see `writfold kb proposals list`)"
    )))
}

fn drop_one(
    session: &Session<'_>,
    stores: &Stores,
    id: &str,
    probe: write::Probe,
    now: i64,
) -> Result<Answer> {
    let found = existing(stores, id)?;
    let stamp = Stamp::for_workspace(session.ws);
    let policy = kb_policy(&session.ws.root);
    let acts = found.act_records();
    check_drop(&policy, &acts, &stamp, session.ws.seat.session.as_deref())?;
    let settlement = Settlement {
        id: id.to_owned(),
        outcome: "dropped".into(),
        record_path: None,
        author: stamp,
        session: session.ws.seat.session.clone(),
        created: crate::time::stamp(now),
    };
    let settled_rel = stores.settle(&found, &settlement, probe)?;
    commit_rel(session.ws, "proposals-drop", settled_rel.as_slice())?;
    let mut answer = Answer::default();
    answer.rows.push(inbox::row(&found));
    let note = if let Some(rel) = settled_rel {
        format!(
            "proposal {id} dropped; nothing was written to the KB (settled in {rel}; nothing removed)"
        )
    } else {
        format!(
            "proposal {id} dropped; nothing was written to the KB ({} removed)",
            copies(&found)
        )
    };
    answer.notes.push(note);
    Ok(answer)
}

fn frame(request: &Place, verb: &str, args: Vec<String>) -> Frame {
    Frame {
        verb: verb.to_owned(),
        args,
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    }
}

/// What removing `found` removes: its one copy, or all of them.
fn copies(found: &Pending) -> String {
    match found.copies.as_slice() {
        [one] => format!("its {} copy", one.store.label()),
        all => format!("all {} copies", all.len()),
    }
}

fn existing(stores: &Stores, id: &str) -> Result<Pending> {
    stores.find(id)?.ok_or_else(|| {
        KbError::Refused(format!(
            "no pending proposal {id} (see `writfold kb proposals list`)"
        ))
    })
}

pub(super) fn commit_rel(ws: &Workspace, verb: &str, rels: &[String]) -> Result<()> {
    if rels.is_empty() {
        return Ok(());
    }
    let mut ops = Vec::new();
    for rel in rels {
        let bytes = crate::files::bytes(ws.root.join(rel))?;
        ops.push(Op::Create {
            path: rel.clone(),
            bytes,
        });
    }
    crate::write::commit::made(ws, verb, &ops)
}

pub(super) fn write_queued(
    session: &Session<'_>,
    stores: &Stores,
    store: Store,
    proposal: &Proposal,
    stamp: Stamp,
    probe: write::Probe,
) -> Result<(Saved, std::path::PathBuf)> {
    match store {
        Store::Local => {
            let (saved, file) = stores.save(Store::Local, proposal, probe)?;
            if matches!(saved, Saved::New) {
                session.ws.trace().written.push(file.display().to_string());
            }
            Ok((saved, file))
        }
        Store::Tracked => {
            let act = ActRecord {
                id: proposal.id.clone(),
                author: stamp,
                session: proposal.session.clone(),
                run: proposal.run.clone(),
                created: proposal.created.clone(),
            };
            let res = stores.save_tracked(proposal, &act, probe)?;
            commit_rel(session.ws, "propose", &res.created_rel)?;
            for rel in &res.created_rel {
                session.ws.trace().written.push(rel.clone());
            }
            Ok((res.saved, res.call_file))
        }
    }
}

/// Validate the call as `record` would (planning only: nothing is written),
/// then queue it unless the chosen store already holds the same act, or the
/// session is at [`CAP`] (counted over both stores).
fn propose(
    session: &Session<'_>,
    stores: &Stores,
    p: &Propose,
    probe: write::Probe,
    now: i64,
) -> Result<Answer> {
    let (kind, args) = codec::encode(&p.write)?;
    validate_write(session, &p.write)?;
    if let Some(id) = &p.session
        && !crate::draft::valid_session(id)
    {
        return Err(KbError::Usage(format!("{id:?} is not a session ID")));
    }
    let run = resolve_run(session, p.run.as_deref())?;
    let act_session = p
        .session
        .clone()
        .or_else(|| session.ws.seat.session.clone());
    let created = crate::time::stamp(now);
    let proposal = Proposal {
        id: super::digest(kind, &args),
        kind: kind.to_owned(),
        args,
        session: act_session.clone(),
        run: run.clone(),
        created: created.clone(),
    };
    let store = p.store.unwrap_or(if stores.tracked_by_default() {
        Store::Tracked
    } else {
        Store::Local
    });
    let stamp = Stamp::for_workspace(session.ws);
    let already = match store {
        Store::Local => stores.holds(Store::Local, &proposal.id),
        Store::Tracked => stores.holds_tracked_act(&proposal.id, act_session.as_deref(), &stamp),
    };
    let mut answer = Answer::default();
    if already {
        if let Some(found) = stores.find(&proposal.id)? {
            answer.rows.push(inbox::row(&found));
        }
        answer
            .notes
            .push("the same call is already proposed; nothing was written".into());
        return Ok(answer);
    }
    let held = super::of_session(stores, act_session.as_deref());
    if held >= CAP && !stores.holds(store, &proposal.id) {
        let who = act_session.as_deref().unwrap_or("(no session)");
        return Err(KbError::Refused(format!(
            "session {who} already holds {held} pending proposals, the cap is {CAP}: accept or drop one first (`writfold kb proposals list`)"
        )));
    }
    let (saved, shown_file) = write_queued(session, stores, store, &proposal, stamp, probe)?;
    if let Some(found) = stores.find(&proposal.id)? {
        answer.rows.push(inbox::row(&found));
    }
    let id = &proposal.id;
    answer.notes.push(match (saved, store) {
        (Saved::Existing, _) => "the same call is already proposed; nothing was written".into(),
        (Saved::New, Store::Local) => format!(
            "queued locally (untracked; lost with this clone). Accept with `writfold kb proposals accept {id}` when the user asks"
        ),
        (Saved::New, Store::Tracked) => format!(
            "queued in the work tree at {} (tracked: commit it with the KB; it is not a record). Accept with `writfold kb proposals accept {id}` when the user asks",
            shown_file.display()
        ),
    });
    Ok(answer)
}

fn validate_write(session: &Session<'_>, write: &Write) -> Result<()> {
    match write {
        Write::Ticket(t) => write::record::ticket(session, t).map(drop),
        Write::Decision(d) => write::record::decision(session, d).map(drop),
        Write::Link(l) => write::record::link(session, l).map(drop),
        Write::Investigation(i) => write::investigation::plan(session, i).map(drop),
        _ => Err(KbError::Usage(
            "propose takes ticket, decision, link or investigation".into(),
        )),
    }
}

pub(super) fn resolve_run(session: &Session<'_>, run: Option<&str>) -> Result<Option<String>> {
    match run {
        Some(named) => Ok(Some(write::run::target(session, Some(named))?.id)),
        None => Ok(
            crate::declared::applies::current_known(session.ws, &session.ws.seat)
                .map(|(found, _)| found)
                .filter(|found| {
                    crate::index::query::record(&session.conn, &found.id).is_ok_and(|r| r.is_some())
                })
                .map(|found| {
                    session.ws.trace().chose = Some((found.id.clone(), found.level));
                    found.id
                }),
        ),
    }
}

/// Every citation token and evidence locator in the arguments that is not
/// fresh, as `<verdict> <target>`.
fn not_fresh(session: &Session<'_>, proposal: &Proposal) -> Result<Vec<String>> {
    let mut cites = Vec::new();
    for value in codec::values(&proposal.args) {
        let found: Vec<_> = tokens(&value)
            .into_iter()
            .filter(|c| !c.illustrative)
            .collect();
        let found = if found.is_empty() {
            locator(&value, 1).into_iter().collect()
        } else {
            found
        };
        for c in found {
            cites.push(Cite::from_citation("proposal", cites.len(), c));
        }
    }
    let checked = stale::check(session, &cites, false)?;
    Ok(cites
        .iter()
        .zip(checked)
        .filter(|(_, checked)| checked.verdict != Verdict::Fresh)
        .map(|(cite, checked)| {
            let why = match &checked.verdict {
                Verdict::Unverifiable(why) => format!("unverifiable ({why})"),
                other => other.name().to_owned(),
            };
            format!("{why} {}", crate::stale::cites::target(&cite.raw))
        })
        .collect())
}

/// Replay a proposal through the ordinary write path. Enforces Law W
/// (`Act::Settle`) and same-session refusal before writing. For tracked
/// proposals, writes `.settled-<8hex>.json` and removes nothing.
fn accept(
    ws: &Workspace,
    tool: &GitTool,
    request: &Place,
    probe: crate::write::Probe,
    stores: &Stores,
    id: &str,
    now: i64,
) -> Result<Output> {
    let found = existing(stores, id)?;
    if found.proposal.kind == super::flow::KIND {
        return super::flow_accept::accept(ws, tool, request, probe, stores, &found, now);
    }
    let stamp = Stamp::for_workspace(ws);
    let policy = kb_policy(&ws.root);
    check_accept(
        &policy,
        &found.act_records(),
        &stamp,
        ws.seat.session.as_deref(),
    )?;
    if found.proposal.kind == super::alias::KIND {
        return super::alias_accept::accept(ws, tool, request, probe, stores, &found, now);
    }
    let proposal = &found.proposal;
    let write = codec::decode(&proposal.kind, &proposal.args)?;
    let stale = {
        let session = Session::open(ws, Some(tool), false, now)?;
        not_fresh(&session, proposal)?
    };
    if !stale.is_empty() {
        return Err(KbError::Refused(format!(
            "proposal {id} holds a citation that is not fresh ({}); re-cite and propose again, or drop it. The proposal is kept",
            stale.join("; ")
        )));
    }
    let mut output = write::execute_kb(ws, request, probe, &write, now)?;
    let record_path = ws.trace().written.last().cloned();
    let settlement = Settlement {
        id: id.to_owned(),
        outcome: "accepted".into(),
        record_path,
        author: stamp.clone(),
        session: ws.seat.session.clone(),
        created: crate::time::stamp(now),
    };
    let settled_rel = stores.settle(&found, &settlement, probe)?;
    commit_rel(ws, "proposals-accept", settled_rel.as_slice())?;
    if !request.json {
        let note = if let Some(rel) = settled_rel {
            format!(
                "# note: proposal {id} accepted by {} (settled in {rel}; nothing removed)\n",
                stamp.format_line()
            )
        } else {
            format!(
                "# note: proposal {id} accepted and removed from the queue ({})\n",
                copies(&found)
            )
        };
        let at = output
            .text
            .trim_end_matches('\n')
            .rfind('\n')
            .map_or(0, |i| i + 1);
        output.text.insert_str(at, &note);
    }
    Ok(output)
}

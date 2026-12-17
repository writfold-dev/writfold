//! Tested observation boundary. The caller supplies trusted roots and an
//! explicit target, not a cached Session, a worker claim or a current pointer.
use super::{Binding, Fault, Source, Target};
use crate::agents::contract::Contract;
use crate::agents::invocation::{self, Record};
use crate::agents::{DefKind, inspect, package};
use crate::plan::{self, Loaded};
use crate::session::Session;
use crate::workspace::{CANCELLED, budgets};
use crate::{deliver, index, runs};
use std::path::Path;
use std::path::PathBuf;
use writfold_domain::ByteCount;
use writfold_runtime::fs::{ContainedRoot, ReadExtent, RelativePath};
use writfold_runtime::git::kb_commit;

// Private evidence failures identify a field, never the bytes or a decoder's
// rendering of them. Truncated reads, even of a valid prefix, are gaps.
fn file(root: &ContainedRoot, name: &str) -> Option<Vec<u8>> {
    let pinned = root.pin(&RelativePath::new(name).ok()?).ok()?;
    let result = pinned.read(ByteCount::new(16 << 20).ok()?).ok()?;
    (result.extent() == ReadExtent::Complete).then(|| result.into_bytes())
}

fn prepared(root: &Path, dir: &str, target: &Target<'_>) -> Result<Record, Fault> {
    let gap = Fault::Missing("invocation");
    let run = target.run;
    let found = invocation::list(root, dir, run);
    let entry = found
        .iter()
        .find(|f| f.id == target.invocation)
        .ok_or(gap)?;
    let record = entry
        .record
        .as_ref()
        .ok()
        .ok_or(Fault::Malformed("invocation"))?;
    let kb = ContainedRoot::open(root).ok().ok_or(gap)?;
    let raw = file(&kb, &entry.path).ok_or(gap)?;
    if raw != invocation::bytes(record) {
        return Err(Fault::Malformed("invocation"));
    }
    if found.iter().any(|f| f.record.is_err()) {
        return Err(Fault::Missing("invocation history"));
    }
    let candidates = deliver::candidate::list(root, dir, run);
    let withdrawn = deliver::withdraw::ids(root, &candidates, run);
    if invocation::state(&found, &candidates, &withdrawn, target.invocation) != "prepared" {
        return Err(Fault::Moved("invocation"));
    }
    Ok(record.clone())
}

fn package_at(dir: &Path, r: &Record, instructions: &[u8]) -> Result<(), Fault> {
    use package::{INPUT, INSTRUCTIONS, PACKET, RECORD};
    let gap = Fault::Missing("package");
    let root = ContainedRoot::open(dir).ok().ok_or(gap)?;
    let get = |name| file(&root, name).ok_or(gap);
    if get(RECORD)? != invocation::bytes(r) {
        return Err(Fault::Mismatch("package invocation"));
    }
    let input = get(INPUT)?;
    let actual = get(INSTRUCTIONS)?;
    if actual != instructions
        || input.len() as u64 != r.input.1
        || invocation::sha(&input) != r.input.2
    {
        return Err(Fault::Mismatch("package"));
    }
    let mut files = vec![(INSTRUCTIONS, actual), (INPUT, input)];
    if let Some((expected, complete)) = &r.packet {
        let bytes = get(PACKET)?;
        if !complete || invocation::sha(&bytes) != *expected {
            return Err(Fault::Mismatch("packet"));
        }
        files.push((PACKET, bytes));
    }
    // The record is outside its own digest. No unbound extra files.
    let entries = std::fs::read_dir(dir).ok().ok_or(gap)?;
    let count = entries
        .take(files.len() + 2)
        .try_fold(0, |n, entry| entry.ok().map(|_| n + 1))
        .ok_or(gap)?;
    root.check_current().ok().ok_or(gap)?;
    if count != files.len() + 1 || package::digest(&files) != r.package {
        return Err(Fault::Mismatch("package"));
    }
    Ok(())
}

fn policy(root: &Path, loaded: &Loaded, r: &Record) -> Result<String, Fault> {
    let graph = &loaded.graph;
    let step = graph
        .current()
        .and_then(|i| graph.steps.get(i))
        .ok_or(Fault::Moved("step"))?;
    if step.path != r.step || !loaded.moved.is_empty() {
        return Err(Fault::Moved("step"));
    }
    // The strict fold's parent covers the exact event and policy prefix,
    // including a repin that happens to adopt the same closure again.
    let parent = graph
        .parent
        .as_ref()
        .filter(|_| graph.pinned)
        .ok_or(Fault::Missing("policy"))?;
    let drift = plan::drift::judge(root, loaded);
    let word = format!("agent:{}", r.agent);
    let pin = plan::pin::gate_in_force(&drift.pins, &word, Some(&step.path));
    if drift.word != "same"
        || drift.pins.len() != graph.policy_cut
        || !plan::agent_pins::names(root, &step.gates, &word)
        || pin.map(|(digest, _)| digest) != Some(r.closure.as_str())
    {
        return Err(Fault::Moved("policy"));
    }
    Ok(parent.clone())
}

pub(super) struct Measurements {
    pub invocation: Result<(PathBuf, String), Fault>,
    pub closure: Result<(String, String), Fault>,
    pub package: Result<String, Fault>,
    pub definition: Result<String, Fault>,
    pub subject: Result<Source, Fault>,
}

fn source(
    session: &Session<'_>,
    subject: &crate::gate::subject::Subject,
    repo: &Path,
) -> Result<Source, Fault> {
    if subject.top != repo {
        return Err(Fault::Mismatch("subject"));
    }
    let git = session.git.as_ref().ok_or(Fault::Missing("git"))?;
    let limits = budgets().ok().ok_or(Fault::Missing("budgets"))?;
    let commit = kb_commit(git, subject.reads(), "HEAD", limits, &CANCELLED)
        .ok()
        .flatten()
        .ok_or(Fault::Missing("commit"))?;
    Ok(Source {
        repo: subject.top.clone(),
        git_dir: subject.git_dir.clone(),
        commit,
    })
}

fn gather(session: &Session<'_>, t: &Target<'_>) -> Result<Measurements, Fault> {
    let root = &session.ws.root;
    let loaded = Loaded::open(session, Some(t.run), Some(t.repo), root)
        .ok()
        .ok_or(Fault::Missing("run"))?;
    if loaded.rec.id != t.run || runs::state(session, &loaded.rec) != "open" {
        return Err(Fault::Moved("run"));
    }
    let subject = loaded.subject.as_ref().ok_or(Fault::Missing("subject"))?;
    let r = prepared(root, &runs::dir(&loaded.rec), t)?;
    if r.step != t.step {
        return Err(Fault::Mismatch("step"));
    }
    let table = inspect::table_at(root, Some(&subject.top));
    let (found, digest) = inspect::decide(&table, &r.agent);
    let agent = found.map(|(p, _)| p).ok_or(Fault::Missing("agent"))?;
    let definition = table
        .find(DefKind::Tool, Contract::TOOL)
        .ok_or(Fault::Missing("tool"))
        .and_then(|d| {
            d.contract
                .filter(|_| agent.tools.iter().any(|id| id == Contract::TOOL))
                .map(Contract::digest)
                .ok_or(Fault::Unsupported("contract"))
        });
    let closure = digest
        .ok()
        .ok_or(Fault::Missing("closure"))
        .and_then(|digest| {
            if digest != r.closure || agent.packet != r.packet.is_some() {
                return Err(Fault::Moved("closure"));
            }
            Ok((policy(root, &loaded, &r)?, digest))
        });
    let package = inspect::instructions(&table, agent)
        .ok()
        .ok_or(Fault::Missing("instructions"))
        .and_then(|bytes| package_at(t.package, &r, &bytes))
        .map(|()| r.package.clone());
    Ok(Measurements {
        invocation: Ok((root.clone(), invocation::sha(&invocation::bytes(&r)))),
        closure,
        package,
        definition,
        subject: source(session, subject, t.repo),
    })
}

/// Reopen the ordinary Core index on each inspection. A concurrent refresh
/// cannot supply half the rows. This is not a lock on the project filesystem.
fn inspect_live(t: &Target<'_>) -> Result<Measurements, Fault> {
    let gap = Fault::Missing("KB snapshot");
    let ws = t.workspace;
    let repo = ws.repo.as_ref().ok_or(gap)?;
    let s = Session::open(ws, Some(t.git), false, crate::time::now())
        .ok()
        .ok_or(gap)?;
    let git = s.git.as_ref().ok_or(gap)?;
    let tx = s.conn.unchecked_transaction().ok().ok_or(gap)?;
    let pin: String = tx
        .query_row("SELECT value FROM meta WHERE key = 'pin'", [], |r| r.get(0))
        .ok()
        .ok_or(gap)?;
    if pin != s.pin.digest || matches!(s.index, index::IndexState::Behind(_)) {
        return Err(Fault::Moved("KB snapshot"));
    }
    let result = gather(&s, t)?;
    tx.commit().ok().ok_or(gap)?;
    if index::observe(ws, repo, git).ok().ok_or(gap)?.pin.digest != pin {
        return Err(Fault::Moved("KB snapshot"));
    }
    Ok(result)
}

pub(super) fn measure(t: &Target<'_>) -> Measurements {
    inspect_live(t).unwrap_or_else(|fault| Measurements {
        invocation: Err(fault),
        closure: Err(Fault::Missing("closure")),
        package: Err(Fault::Missing("package")),
        definition: Err(Fault::Missing("profile")),
        subject: Err(Fault::Missing("subject")),
    })
}

/// A snapshot for comparison, not authority to execute a tool.
pub fn bind_read(t: &Target<'_>) -> Result<Binding, Fault> {
    let m = inspect_live(t)?;
    Ok(Binding {
        invocation: m.invocation?,
        definition: m.definition?,
        closure: m.closure?,
        package: m.package?,
        subject: m.subject?,
    })
}

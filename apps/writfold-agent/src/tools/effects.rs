//! What each tool's call does (#1350), in the act and the place of each
//! target: the tools' `effects()`. Nothing here decides anything.
pub(crate) mod places;
#[cfg(test)]
pub(crate) use places::Paths;

use crate::tools::run::args;
use crate::tools::web::address;
use writfold_harness::id::AgentId;
use writfold_harness::tool::Call;
use writfold_harness::wants::{Act, At, Places, Want, Wants};

/// The words of a command line, or the whole line where it has none.
pub(crate) fn command(line: &str) -> Vec<String> {
    writfold_harness::argv::words(line).unwrap_or_else(|| vec![line.to_owned()])
}

/// The free run a command or a gate takes when it is already held.
fn free(name: Vec<String>) -> Want {
    Want::new(Act::Run, At::Guarded, name)
}

/// What `posts()` finds in the line, and no sandbox when the call says so.
fn beyond_sandbox(asked: &args::Asked, line: &str) -> Vec<Want> {
    let mut all = Vec::new();
    let (commit, push) = writfold_harness::standings::posted(line);
    // A commit typed here leaves as a publish does, and `commit` turned off
    // refuses it too.
    if commit {
        all.push(Want::tree(Act::Commit));
        all.push(Want::tree(Act::Publish));
    }
    if push {
        all.push(Want::new(Act::Push, At::Beyond, command(line)));
    }
    if asked.outside {
        all.push(free(command(line)));
    }
    all
}

/// The folders the host resolved when the call arrived.
fn folders(agent: AgentId, want: &Call, places: &dyn Places) -> Vec<Want> {
    let folder = |shown: &writfold_harness::event::Shown| {
        let act = if shown.write { Act::Write } else { Act::Read };
        // A folder to read is placed as `read` and `search` place theirs: a
        // reserved one beyond the trees is not free for being reserved.
        let (at, name) = match shown.write {
            true => places.path(agent, &shown.path),
            false => places.reading(agent, &shown.path),
        };
        Want::new(act, at, name)
    };
    want.shows.iter().map(folder).collect()
}

pub(crate) fn run(agent: AgentId, want: &Call, places: &dyn Places) -> Result<Wants, String> {
    let asked = args::parse(&want.args)?;
    let words = command(&want.subject);
    let mut must = vec![Want::new(Act::Run, At::Tree, words.clone())];
    if asked.write {
        must.push(Want::tree(Act::Write));
    }
    if asked.network {
        must.push(Want::new(Act::Reach, At::Beyond, words.clone()));
    }
    must.extend(folders(agent, want, places));
    must.extend(beyond_sandbox(&asked, &want.subject));
    // A call that asks for no sandbox already must have the free run.
    let would = (!asked.outside).then(|| free(words));
    Ok(Wants {
        must,
        would: would.into_iter().collect(),
    })
}

/// What a scripted screen's `run` call does, for its box.
pub(crate) fn scripted(call: &Call) -> Vec<Want> {
    let wants = run(call.agent, call, &writfold_harness::wants::Unread);
    wants.map(|wants| wants.must).unwrap_or_default()
}

/// The fetch of one origin, guarded where it is this machine or a private
/// network that `listed`, the operator's origins, does not hold (#1355).
pub(crate) fn web(
    want: &Call,
    listed: &[String],
    resolve: &address::Resolve,
) -> Result<Wants, String> {
    let url = want.subject.trim();
    let origin = writfold_harness::web::origin_of(url)
        .ok_or_else(|| format!("web: {url} is not an http or https address"))?;
    let fetch = address::want(&origin, listed, resolve);
    Ok(Wants::must(vec![fetch]))
}

impl crate::tools::Kb {
    /// Whether the verb line runs a gate whose definition declares the
    /// network, or re-runs a receipt that recorded it (#456), read in the agent's own tree. The harness journals
    /// the answer with the call.
    pub fn gate_needs_network(&self, agent: writfold_harness::id::AgentId, line: &str) -> bool {
        let Ok(words) = crate::tools::kb_words(line) else {
            return false;
        };
        let (Some("gate"), Some(verb), Some(given)) = (
            words.first().map(String::as_str),
            words.get(1).map(String::as_str),
            words.get(2),
        ) else {
            return false;
        };
        let Ok(cwd) = self.trees.root(agent, &self.cwd) else {
            return false;
        };
        match verb {
            "run" => writfold_kb::gate::contain::declares_network(&self.kb, &cwd, given),
            "verify" => writfold_kb::gate::contain::receipt_declares_network(&self.kb, &cwd, given),
            _ => false,
        }
    }
}

/// A gate to run: its network when it declares one, and a free run when one
/// is held.
fn gate(want: &Call, gate: String) -> Wants {
    let mut must = vec![Want::new(Act::Gate, At::Tree, vec![gate.clone()])];
    if want.net {
        must.push(Want::new(Act::Reach, At::Beyond, vec![gate.clone()]));
    }
    Wants {
        must,
        would: vec![free(vec![gate])],
    }
}

/// `stale` and `check`: `act` on the KB (a read of it, which the stored
/// verdicts always answer, unless `--record` writes them), and what each of
/// `checkers` would use: the sandbox, the network
/// for one that declares it, and no sandbox where that is held (#1280).
fn checked(act: Act, checkers: &[(String, bool)]) -> Wants {
    let mut would = Vec::new();
    for (name, network) in checkers {
        would.push(Want::new(Act::Run, At::Tree, vec![name.clone()]));
        if *network {
            would.push(Want::new(Act::Reach, At::Beyond, vec![name.clone()]));
        }
    }
    if !checkers.is_empty() {
        would.push(free(
            checkers.iter().map(|(name, _)| name.clone()).collect(),
        ));
    }
    Wants {
        must: vec![Want::tree(act)],
        would,
    }
}

/// What a `kb` verb line does, with `checkers` those its KB would start.
#[cfg(test)]
pub(crate) fn kb(want: &Call, checkers: &[(String, bool)]) -> Result<Wants, String> {
    kb_doing(want, crate::tools::kb::reads::does(&want.subject), checkers)
}

/// [`kb`] for a line already read.
pub(crate) fn kb_doing(
    want: &Call,
    does: crate::tools::kb::reads::Does,
    checkers: &[(String, bool)],
) -> Result<Wants, String> {
    let words = crate::tools::kb_words(&want.subject)?;
    let word = |at: usize| words.get(at).map(String::as_str);
    Ok(match (word(0), word(1)) {
        (Some("gate"), Some("run" | "verify")) => gate(want, word(2).unwrap_or("").to_owned()),
        _ if does.checks => checked(does.act, checkers),
        _ => Wants::one(does.act),
    })
}

/// One act on the path a call names, where it lies.
fn on_path(act: Act, (at, name): (At, Vec<String>)) -> Wants {
    Wants::must(vec![Want::new(act, at, name)])
}

/// The path a `search` call names; the work tree when none.
pub(crate) fn searched(args: &str) -> String {
    let args: serde_json::Value = serde_json::from_str(args).unwrap_or_default();
    args["path"].as_str().unwrap_or(".").to_owned()
}

/// Refused before it is judged: what no file tool opens.
fn open_to(agent: AgentId, path: &str, places: &dyn Places) -> Result<(), String> {
    places.barred(agent, path).map_or(Ok(()), Err)
}

#[cfg(test)]
pub(crate) fn edit(agent: AgentId, want: &Call, places: &dyn Places) -> Result<Wants, String> {
    edit_with(agent, want, places, &|_| false)
}

/// What `edit` asks of the authority (#1584, #1736): Write on every named
/// path (including a move's target and every entry in `changes`), plus Read
/// beside Write when the agent has no view from its own `read` or `edit`.
pub(crate) fn edit_with(
    agent: AgentId,
    want: &Call,
    places: &dyn Places,
    needs_read: &dyn Fn(&str) -> bool,
) -> Result<Wants, String> {
    let args: serde_json::Value = serde_json::from_str(&want.args).unwrap_or_default();
    if args.get("undo").is_some() {
        return Ok(Wants::one(Act::Write));
    }
    let mut must = Vec::new();
    let mut add = |path: &str, creates_only: bool, move_dst: Option<&str>| -> Result<(), String> {
        open_to(agent, path, places)?;
        places.unwritten(agent, path).map_or(Ok(()), Err)?;
        let (wat, wname) = places.path(agent, path);
        must.push(Want::new(Act::Write, wat, wname));
        if let Some(dst) = move_dst {
            open_to(agent, dst, places)?;
            places.unwritten(agent, dst).map_or(Ok(()), Err)?;
            let (dat, dname) = places.path(agent, dst);
            must.push(Want::new(Act::Write, dat, dname));
        }
        if !creates_only && needs_read(path) {
            let (rat, rname) = places.reading(agent, path);
            must.push(Want::new(Act::Read, rat, rname));
        }
        Ok(())
    };
    if let Some(list) = args.get("changes").and_then(serde_json::Value::as_array) {
        for item in list {
            let path = item["path"].as_str().unwrap_or("");
            let creates_only = item.get("create").is_some();
            let move_dst = item.get("move").and_then(serde_json::Value::as_str);
            add(path, creates_only, move_dst)?;
        }
        if must.is_empty() {
            must.push(Want::tree(Act::Write));
        }
        return Ok(Wants::must(must));
    }
    let creates_only = args.get("create").is_some();
    let move_dst = args.get("move").and_then(serde_json::Value::as_str);
    add(&want.subject, creates_only, move_dst)?;
    Ok(Wants::must(must))
}

pub(crate) fn read(agent: AgentId, want: &Call, places: &dyn Places) -> Result<Wants, String> {
    use crate::tools::read::address::{Address, resolve};
    match resolve(&want.subject)? {
        Address::Agent(_)
        | Address::Agents
        | Address::Result(_)
        | Address::Task(_)
        | Address::Change(_) => Ok(Wants::one(Act::Read)),
        Address::Kb(_) => Ok(Wants::one(Act::Kb)),
        Address::Git { path, .. } => {
            let rel = if path.is_empty() { "." } else { path.as_str() };
            open_to(agent, rel, places)?;
            Ok(on_path(Act::Read, places.reading(agent, rel)))
        }
        Address::File(_) => {
            open_to(agent, &want.subject, places)?;
            Ok(on_path(Act::Read, places.reading(agent, &want.subject)))
        }
    }
}

pub(crate) fn search(agent: AgentId, want: &Call, places: &dyn Places) -> Result<Wants, String> {
    let root = searched(&want.args);
    open_to(agent, &root, places)?;
    Ok(on_path(Act::Read, places.reading(agent, &root)))
}

pub(crate) fn commit(want: &Call) -> Wants {
    let branch = want.commit.as_ref().and_then(|plan| plan.branch.clone());
    let name = branch.into_iter().collect();
    Wants::must(vec![Want::new(Act::Commit, At::Tree, name)])
}

/// One push of a local branch to a remote (#858): `Act::Push` at `At::Beyond`.
pub(crate) fn push(want: &Call) -> Wants {
    let name = want
        .commit
        .as_ref()
        .and_then(|plan| plan.push.as_ref())
        .map(|push| vec![push.remote.clone(), push.branch.clone()])
        .unwrap_or_else(|| vec![want.subject.clone()]);
    Wants::must(vec![Want::new(Act::Push, At::Beyond, name)])
}

/// A new worktree (or removal of an existing linked worktree, #1738):
/// one write, of the folder, where the classifier says that folder lies.
pub(crate) fn worktree(agent: AgentId, want: &Call, places: &dyn Places) -> Wants {
    let made = (want.commit.as_deref()).and_then(|plan| plan.made.as_ref());
    let path = made
        .map(|m| m.path.as_str())
        .or_else(|| (want.commit.as_deref()).and_then(|plan| plan.folder.as_deref()));
    let (at, folder) = path.map_or((At::Beyond, Vec::new()), |p| places.path(agent, p));
    Wants::must(vec![Want::new(Act::Write, at, folder)])
}

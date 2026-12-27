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

/// Whether the verb line starts the checkers.
pub(crate) fn asks_checkers(words: &[String]) -> bool {
    let has = |wanted: &[&str]| words.iter().any(|word| wanted.contains(&word.as_str()));
    match words.first().map(String::as_str) {
        Some("check" | "checker") => true,
        Some("stale") => !has(&["--offline", "--cached"]),
        // `cite make --kind K` asks K's checker; `vocab` is Core's own.
        Some("cite") => {
            let kind = (words.iter().zip(words.iter().skip(1)))
                .find_map(|(flag, kind)| (flag == "--kind").then_some(kind.as_str()));
            let joined = words.iter().find_map(|word| word.strip_prefix("--kind="));
            kind.or(joined).is_some_and(|kind| kind != "vocab")
        }
        _ => false,
    }
}

/// What a `kb` verb line does, with `checkers` those its KB would start.
pub(crate) fn kb(want: &Call, checkers: &[(String, bool)]) -> Result<Wants, String> {
    let words = crate::tools::kb_words(&want.subject)?;
    let word = |at: usize| words.get(at).map(String::as_str);
    Ok(match (word(0), word(1)) {
        (Some("gate"), Some("run" | "verify")) => gate(want, word(2).unwrap_or("").to_owned()),
        _ => {
            let act = crate::tools::kb::reads::act(&want.subject);
            match asks_checkers(&words) {
                true => checked(act, checkers),
                false => Wants::one(act),
            }
        }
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

pub(crate) fn edit(agent: AgentId, want: &Call, places: &dyn Places) -> Result<Wants, String> {
    open_to(agent, &want.subject, places)?;
    Ok(on_path(Act::Write, places.path(agent, &want.subject)))
}

pub(crate) fn read(agent: AgentId, want: &Call, places: &dyn Places) -> Result<Wants, String> {
    // What a tool kept of this session is no path.
    if crate::tools::kept(&want.subject) {
        return Ok(Wants::one(Act::Read));
    }
    open_to(agent, &want.subject, places)?;
    Ok(on_path(Act::Read, places.reading(agent, &want.subject)))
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

/// A new worktree: one write, of the new folder, where the classifier says
/// that folder lies.
pub(crate) fn worktree(agent: AgentId, want: &Call, places: &dyn Places) -> Wants {
    let made = (want.commit.as_deref()).and_then(|plan| plan.made.as_ref());
    let (at, folder) = made.map_or((At::Beyond, Vec::new()), |made| {
        places.path(agent, &made.path)
    });
    Wants::must(vec![Want::new(Act::Write, at, folder)])
}

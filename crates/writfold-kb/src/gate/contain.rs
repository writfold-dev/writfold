//! Containing a gate's command (#456, `docs/rfcs/2026-12-18-harness-effect-kernels.md`).
//! A mechanical or observed gate may declare
//!
//! ```toml
//! outputs = ["target"]   # tree-relative places its command may write
//! network = "allowed"    # only when it needs the network
//! ```
//!
//! Both are part of the definition's digest, so a receipt covers them. A
//! gate that declares `outputs` (even `[]`) is *contained* when it runs: the
//! work tree is read-only, only its outputs and `{artifacts}` are writable,
//! `.git`, `.writfold/` and the KB stay read-only, the home folder is hidden
//! and there is no network unless the definition says so.
//!
//! How a command starts is the proved kernel's answer
//! ([`writfold_core::native::authority::binds`], #1352): through the harness's
//! `kb` tool a gate is never run uncontained and is refused when it declares no
//! outputs, when containment is unavailable, or when it declares the network
//! and the operator has not approved it; through `writfold kb gate run`
//! (under Claude Code, or typed by a person) it is contained when it can be
//! and otherwise runs as it always did, with `contained = false` on its
//! receipt. The sandbox is [`writfold_runtime::contain`]; this is
//! containment, not proof.
use crate::defs::{Check, Field};
use crate::error::{KbError, Result};
use crate::stale::checker::Checkers;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Component, Path, PathBuf};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use writfold_core::guard::Fact;
use writfold_core::native::authority::{Act, At, Effect, NoStart, Start, binds};
use writfold_runtime::contain::{self, Tools};
use writfold_runtime::fs::{ContainedRoot, RelativePath};

/// Which door a gate's command is started from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Door {
    /// The harness's `kb` tool: an agent asked for it.
    Agent,
    /// `writfold kb gate run` as an operator (or another tool, such as
    /// Claude Code) types it.
    Cli,
}

/// At most this many declared outputs.
pub const MAX_OUTPUTS: usize = 16;
/// The one value `network` takes.
pub const ALLOWED: &str = "allowed";

/// What a gate declares it may write and reach.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Cover {
    pub outputs: Vec<String>,
    pub network: bool,
}

/// Who is asking for a command to start, and what that door allows.
#[derive(Clone, Debug)]
pub struct Contain {
    pub door: Door,
    /// The session's tool roots, bound read-only.
    pub tools: Tools,
    /// The operator approved this call's network for a gate that declares it.
    pub approved: bool,
    /// The call that asked, as `<session>:<call>`: the attempt ledger tags
    /// the attempt with it, so a session that dies can find its own (#456).
    pub by: Option<String>,
    /// Set by whoever waits for a gate's command, to end it early (#871).
    pub stop: Option<Arc<AtomicBool>>,
    /// How the checkers of `stale` start for this caller (#1280).
    pub checkers: Checkers,
    /// Set when a gate was refused because it declares no `outputs`, for a
    /// caller that may then run it from the command line's door (#1449).
    pub undeclared: Arc<AtomicBool>,
    /// Who asked for `--allow-secret-shape` on this invocation (#1824).
    pub allow_secret_shape: crate::workspace::SecretBypass,
    /// Host-vouched author witness for in-process harness calls (#1847).
    pub witness: Option<crate::workspace::HostWitness>,
}

impl Default for Contain {
    /// The command line: contain when possible, say so on the receipt.
    fn default() -> Self {
        Contain {
            door: Door::Cli,
            tools: Tools::default(),
            approved: false,
            by: None,
            stop: None,
            checkers: Checkers::Free,
            undeclared: Arc::default(),
            allow_secret_shape: crate::workspace::SecretBypass::None,
            witness: None,
        }
    }
}

/// A reserved first component: never a declared output.
fn reserved(name: &std::ffi::OsStr) -> bool {
    name == ".git" || name == ".writfold"
}

/// Why `output` cannot be a declared output, if so.
pub fn refused_output(output: &str) -> Option<String> {
    let path = Path::new(output);
    if output.is_empty() || path.is_absolute() {
        return Some("must be a path inside the work tree, relative to it".into());
    }
    for part in path.components() {
        match part {
            Component::Normal(name) if reserved(name) => {
                return Some("is `.git` or `.writfold`, which a gate never writes".into());
            }
            Component::Normal(_) | Component::CurDir => {}
            _ => return Some("must not contain `..`".into()),
        }
    }
    (path.components().all(|p| matches!(p, Component::CurDir)))
        .then(|| "is the work tree itself".into())
}

/// `outputs` and `network`: for a command gate on a repository only.
pub fn check(c: &mut Check<'_>, class: &str) -> Option<Option<Cover>> {
    let candidate = matches!(c.doc.get("subject").map(|e| &e.value),
        Some(crate::defs::Slot::Value(v)) if matches!(&v.value, crate::defs::Value::Str(t) if t.text == "candidate"));
    if candidate || !matches!(class, "mechanical" | "observed") {
        let why = "`outputs` and `network` are for mechanical and observed gates on a repository";
        let a = !c.not_here(
            "outputs",
            why.to_owned(),
            "only a repository command gate takes it",
        );
        let b = !c.not_here(
            "network",
            why.to_owned(),
            "only a repository command gate takes it",
        );
        return (a && b).then_some(None);
    }
    let outputs = match c.list("outputs") {
        Field::Absent => None,
        Field::Bad => return None,
        Field::Got(list) => Some(list),
    };
    let network = match c.text("network") {
        Field::Absent => false,
        Field::Bad => return None,
        Field::Got(t) if t.str() == ALLOWED => true,
        Field::Got(t) => {
            c.error(
                "value.form",
                Some(t.span),
                format!("network is \"{ALLOWED}\" or absent"),
            )
            .label("not a network setting");
            return None;
        }
    };
    let Some(list) = outputs else {
        if network {
            let why = "`network` needs `outputs`: a gate that declares what it may reach declares what it may write (`outputs = []` for none)";
            c.missing("outputs", why, "outputs = []");
            return None;
        }
        return Some(None);
    };
    let mut ok = true;
    if list.value.len() > MAX_OUTPUTS {
        c.error(
            "value.form",
            Some(list.span),
            format!("`outputs` names at most {MAX_OUTPUTS} places"),
        )
        .label("too many places");
        ok = false;
    }
    for (n, name) in list.value.iter().enumerate() {
        if let Some(why) = refused_output(name.str()) {
            c.error(
                "value.form",
                Some(name.span),
                format!("outputs {:?} {why}", name.str()),
            )
            .label("not a declarable place");
            ok = false;
        } else if list.value[..n].iter().any(|o| o.str() == name.str()) {
            c.error(
                "value.form",
                Some(name.span),
                format!("outputs names {:?} twice", name.str()),
            )
            .label("repeated");
            ok = false;
        }
    }
    ok.then(|| {
        Some(Cover {
            outputs: list.value.into_iter().map(|t| t.value.text).collect(),
            network,
        })
    })
}

/// The definition-digest lines for a declared cover; nothing when none.
pub fn canonical(cover: Option<&Cover>) -> String {
    match cover {
        None => String::new(),
        Some(c) => format!(
            "outputs={}\nnetwork={}\n",
            serde_json::to_string(&c.outputs).unwrap_or_default(),
            c.network
        ),
    }
}

/// How the command starts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum How {
    /// As before: uncontained, and the receipt says `contained = false`.
    Open,
    /// In the sandbox, with the network when `network`.
    Contained { network: bool },
}

/// The kernel's decision for this request and gate; a refusal is an error
/// before anything is recorded.
pub fn decide(contain: &Contain, cover: Option<&Cover>, gate: &str) -> Result<How> {
    let door = contain.door;
    let declared = cover.is_some();
    let network = cover.is_some_and(|c| c.network);
    if door == Door::Agent {
        if !declared {
            contain.undeclared.store(true, Ordering::SeqCst);
            return Err(KbError::Refused(format!(
                "gate {gate} declares no `outputs`, so its command cannot be contained, and a gate run through the agent is never run uncontained\nnext: declare what it writes in .writfold/gates/{gate}.toml (`outputs = [\"target\"]`, or `outputs = []` for nothing but {{artifacts}})"
            )));
        }
        if network && !contain.approved {
            return Err(KbError::Refused(format!(
                "gate {gate} declares network = \"{ALLOWED}\" and the operator has not approved it for this call\nnext: ask the operator to approve this exact call, or to run `writfold kb gate run {gate}` in a terminal"
            )));
        }
    }
    let needs_probe = declared || door == Door::Agent;
    let contained = if needs_probe && contain::available() {
        Fact::Met
    } else {
        Fact::Unmet
    };
    let effect = |act, at| Effect {
        act,
        at,
        name: Vec::new(),
        call: 0,
    };
    let mut held = vec![effect(Act::Gate, At::Tree)];
    if network && (door == Door::Cli || contain.approved) {
        held.push(effect(Act::Reach, At::Beyond));
    }
    if door == Door::Cli && (!declared || contained != Fact::Met) {
        held.push(effect(Act::Run, At::Guarded));
    }
    match binds(&held, contained) {
        Start::Contained { network, .. } => Ok(How::Contained { network }),
        Start::Free => Ok(How::Open),
        Start::Refused(NoStart::Uncontained | NoStart::NotHeld) => Err(KbError::Refused(format!(
            "gate {gate} cannot run here: containment (bubblewrap with user namespaces) is not available, and a gate run through the agent is never run uncontained\nnext: the operator runs `writfold kb gate run {gate}` in a terminal"
        ))),
    }
}

/// What the spawn needs besides the command: the KB (kept read-only), the
/// tool roots, and the declared cover.
pub struct Guard<'a> {
    pub kb: &'a Path,
    pub tools: &'a Tools,
    pub cover: &'a Cover,
    pub network: bool,
    pub stop: Option<&'a AtomicBool>,
    /// The submodules the tree registers, from its top: the `.git` of one
    /// that an output holds stays read-only.
    pub submodules: Vec<String>,
}

impl Guard<'_> {
    /// With the submodules of the tree the command runs in.
    pub fn holding(self, submodules: Vec<String>) -> Self {
        Self { submodules, ..self }
    }
}

/// Where `path` lies, links followed, when it need not exist: from the
/// nearest part of it that does. None when a link on the way leads nowhere.
fn lies(path: &Path) -> Option<PathBuf> {
    let at = path.ancestors().find(|at| at.symlink_metadata().is_ok())?;
    let real = std::fs::canonicalize(at).ok()?;
    // Component by component: joining an empty rest would leave a stroke.
    let mut real = real;
    real.extend(path.strip_prefix(at).ok()?.components());
    Some(real)
}

/// Whether `at` is a file with another name somewhere.
fn more_names(at: &Path) -> bool {
    at.symlink_metadata()
        .is_ok_and(|found| found.is_file() && found.nlink() > 1)
}

/// Whether `real` is strictly inside `root` and no part of the way there is
/// reserved.
fn open_to_gates(root: &Path, real: &Path) -> bool {
    real.strip_prefix(root).is_ok_and(|rest| {
        !rest.as_os_str().is_empty() && !rest.components().any(|c| reserved(c.as_os_str()))
    })
}

/// The declared outputs under `top`, each created when missing (a
/// directory); a place that resolves outside `top` or into a reserved
/// place is refused.
pub fn outputs(top: &Path, cover: &Cover) -> std::result::Result<Vec<PathBuf>, String> {
    let root = std::fs::canonicalize(top).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for name in &cover.outputs {
        if let Some(why) = refused_output(name) {
            return Err(format!("output {name:?} {why}"));
        }
        let at = root.join(name);
        let refused =
            || format!("output {name:?} resolves outside the work tree or into .git or .writfold");
        // What is judged is where it lies, and what is made and bound is
        // that place: no link is followed after this look.
        let real = lies(&at)
            .filter(|real| open_to_gates(&root, real))
            .ok_or_else(refused)?;
        let rest = (real.strip_prefix(&root)).map_err(|e| format!("{} ({e})", refused()))?;
        let rest = RelativePath::new(rest).map_err(|e| format!("output {name:?}: {e}"))?;
        // One that is there, a file as much as a folder, is not made.
        if real.symlink_metadata().is_err() {
            (ContainedRoot::open(&root).and_then(|root| root.make_folders(&rest)))
                .map_err(|e| format!("output {name:?}: {e}"))?;
        }
        if more_names(&real) {
            return Err(format!(
                "output {name:?} is a file with more than one name (a hard link), and a write to it changes them all: make it a file of its own (cp {name} {name}.new && mv {name}.new {name})"
            ));
        }
        out.push(real);
    }
    Ok(out)
}

fn at<'a>(value: &'a serde_json::Value, path: &[&str]) -> Option<&'a serde_json::Value> {
    path.iter().try_fold(value, |v, key| v.get(key))
}

/// `command.outputs` and `command.network`: present for a gate that declared them.
pub fn cover_of(value: &serde_json::Value) -> std::result::Result<Option<Cover>, String> {
    match at(value, &["command", "outputs"]) {
        None => Ok(None),
        Some(_) => Ok(Some(Cover {
            outputs: strings_or_empty(value, &["command", "outputs"])?,
            network: at(value, &["command", "network"])
                .and_then(serde_json::Value::as_bool)
                .ok_or("command.network is missing or not true/false")?,
        })),
    }
}

fn strings_or_empty(
    value: &serde_json::Value,
    path: &[&str],
) -> std::result::Result<Vec<String>, String> {
    match at(value, path) {
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .map(|i| i.as_str().map(str::to_owned))
            .collect::<Option<Vec<String>>>()
            .ok_or_else(|| format!("{} is not a list of strings", path.join("."))),
        _ => Err(format!("{} is not a list of strings", path.join("."))),
    }
}

/// Whether gate `id`, as the repository at `cwd` defines it, declares the
/// network. Reading a definition runs nothing; any failure is `false`, and
/// Core refuses an unapproved network at the run in any case.
pub fn declares_network(kb: &Path, cwd: &Path, id: &str) -> bool {
    let top = crate::workspace::find_repo(cwd)
        .ok()
        .flatten()
        .map(|repo| repo.work_tree);
    super::def::find_repository(kb, top.as_deref(), id)
        .is_ok_and(|d| d.contain.is_some_and(|cover| cover.network))
}

/// Whether the receipt `given` (as `gate verify` is given it) recorded a
/// gate that declared the network: verifying it re-runs the command, so it
/// asks like the run did. Anything unreadable is `false`; Core refuses an
/// unapproved network at the re-run in any case.
pub fn receipt_declares_network(kb: &Path, cwd: &Path, given: &str) -> bool {
    let Ok((path, run, name)) = super::verify::file(kb, cwd, given) else {
        return false;
    };
    crate::files::text(path)
        .ok()
        .and_then(|text| super::receipt::parse(&text, &run, &name).ok())
        .and_then(|r| r.cover)
        .is_some_and(|cover| cover.network)
}

/// The decision and, when the command runs contained, its guard.
pub fn guard<'a>(
    contain: &'a Contain,
    cover: Option<&'a Cover>,
    (gate, kb): (&str, &'a Path),
) -> Result<Option<Guard<'a>>> {
    Ok(match (decide(contain, cover, gate)?, cover) {
        (How::Contained { network }, Some(cover)) => Some(Guard {
            kb,
            tools: &contain.tools,
            cover,
            network,
            stop: contain.stop.as_deref(),
            submodules: Vec::new(),
        }),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    use super::{Cover, outputs};
    use writfold_runtime::testdir::Dir;

    /// An output is judged by where it leads, at every part of the way, and
    /// nothing is made there first (#1518).
    #[test]
    fn an_output_that_leads_into_a_reserved_place_is_refused() -> std::io::Result<()> {
        let dir = Dir::new("gate-outputs")?;
        let top = dir.join("top");
        std::fs::create_dir_all(top.join("sub/.git"))?;
        std::fs::create_dir_all(dir.join("away"))?;
        std::os::unix::fs::symlink("sub/.git", top.join("git"))?;
        std::os::unix::fs::symlink(dir.join("away"), top.join("out"))?;
        for name in ["git", "git/hooks", "out/new"] {
            let cover = Cover {
                outputs: vec![name.to_owned()],
                network: false,
            };
            let said = outputs(&top, &cover).err().unwrap_or_default();
            assert!(said.contains("resolves outside"), "{name}: {said}");
        }
        assert!(!top.join("sub/.git/hooks").exists());
        assert!(!dir.join("away/new").exists());
        Ok(())
    }
}

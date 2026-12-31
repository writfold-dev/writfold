//! Pure state tracking and verdict-aware conflict classification for
//! concurrent tool execution (#919, #1748).
//!
//! Two calls may run concurrently ONLY when Core's proved
//! [`writfold_core::native::batch::apart`] returns `true`: neither writes the
//! whole box in the same tree, neither writes what the other reads or writes,
//! and neither writes any cell that the verdict on the other read.
use crate::{
    engine::{Engine, Tree, recheck},
    id::{AgentId, CallId},
    site::Site,
    tool::{Allowed, Call, Kind},
    wants::{Act, At},
};
use writfold_core::native::batch;

#[cfg(test)]
mod tests;

/// Maximum number of tool calls executing concurrently (#919, #1748).
pub(super) const MAX_RUNNING: usize = 8;

/// One logical cell read or written by a tool call (#1748).
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Cell {
    /// A specific file path inside `Tree`.
    File(Tree, String),
    /// The entire tree (a contained command that may read or write any path).
    TreeWhole(Tree),
    /// Per-agent read-range ledger chain for one file: two reads of one file by
    /// the same agent run in written order, while reads of distinct files are
    /// apart (#1748).
    ReadLedger(AgentId, String),
    /// The knowledge-base store (records, plans, gates, index).
    Kb,
    /// A named host ledger/skill target.
    Target(String),
}

#[derive(Clone, Debug)]
pub(in crate::drive) struct ActiveCall {
    pub call: Call,
    pub spec: CallSpec,
    pub cancelled: bool,
}

#[derive(Debug, Default)]
pub(in crate::drive) struct Running {
    active: Vec<ActiveCall>,
}

impl Running {
    pub(in crate::drive) fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    pub(super) fn len(&self) -> usize {
        self.active.len()
    }

    /// Whether `spec` may start now: within [`MAX_RUNNING`] and `apart` from
    /// every currently running call and every earlier blocked waiting call.
    pub(super) fn can_start_after(&self, spec: &CallSpec, earlier: &[CallSpec]) -> bool {
        if self.active.len() >= MAX_RUNNING {
            return false;
        }
        if spec.is_compose {
            return self.active.is_empty() && earlier.is_empty();
        }
        self.active.iter().all(|r| specs_apart(&r.spec, spec))
            && earlier.iter().all(|prev| specs_apart(prev, spec))
    }

    /// Whether a consultation at `site` for an agent in `tree` must wait for
    /// an active writer before reading the tree or KB.
    ///
    /// `MailSend` and `MailDeliver` never wait so operator mail to a running
    /// child queues and renders immediately (#919).
    pub(super) fn blocks_consult(&self, tree: Tree, site: Site) -> bool {
        if matches!(site, Site::MailSend | Site::MailDeliver) {
            return false;
        }
        self.active.iter().any(|r| {
            r.spec.uncontained
                || r.spec.writes_kb
                || ((r.spec.writes_tree || r.spec.writes_box) && r.spec.tree == tree)
        })
    }

    pub(super) fn any_writer(&self) -> bool {
        self.active
            .iter()
            .any(|r| r.spec.uncontained || r.spec.writes_kb || r.spec.writes_tree)
    }

    pub(super) fn insert(&mut self, active: ActiveCall) {
        self.active.push(active);
    }

    pub(in crate::drive) fn mark_cancelled(&mut self, call: CallId) -> bool {
        if let Some(entry) = self.active.iter_mut().find(|r| r.call.id == call) {
            entry.cancelled = true;
            return true;
        }
        false
    }

    pub(super) fn finish(&mut self, call: CallId) -> Option<ActiveCall> {
        let pos = self.active.iter().position(|r| r.call.id == call)?;
        Some(self.active.remove(pos))
    }
}

#[derive(Clone, Debug)]
pub(super) struct CallSpec {
    pub tree: Tree,
    pub writes_tree: bool,
    pub writes_box: bool,
    pub writes_kb: bool,
    pub writes_freshness: bool,
    pub uncontained: bool,
    pub serial: bool,
    pub is_compose: bool,
    pub reads: Vec<Cell>,
    pub writes: Vec<Cell>,
    pub verdict_reads: Vec<String>,
}

/// Whether two calls are independent according to Core's proved
/// [`writfold_core::native::batch::apart`] kernel (#1748).
pub(super) fn specs_apart(a: &CallSpec, b: &CallSpec) -> bool {
    if a.serial || b.serial || a.is_compose || b.is_compose {
        return false;
    }
    let same_tree = a.tree == b.tree;
    let a_box = a.uncontained || (same_tree && a.writes_box);
    let b_box = b.uncontained || (same_tree && b.writes_box);
    let ww = cells_overlap(&a.writes, &b.writes);
    let wr = cells_overlap(&a.writes, &b.reads);
    let rw = cells_overlap(&b.writes, &a.reads);
    let a_bv = writes_verdict(a, &b.verdict_reads);
    let b_av = writes_verdict(b, &a.verdict_reads);
    batch::apart(a_box, b_box, ww, wr, rw, a_bv, b_av)
}

fn cell_overlaps(a: &Cell, b: &Cell) -> bool {
    match (a, b) {
        (Cell::File(ta, pa), Cell::File(tb, pb)) => ta == tb && pa == pb,
        (Cell::File(ta, _), Cell::TreeWhole(tb)) | (Cell::TreeWhole(ta), Cell::File(tb, _)) => {
            ta == tb
        }
        (Cell::TreeWhole(ta), Cell::TreeWhole(tb)) => ta == tb,
        (Cell::ReadLedger(aa, pa), Cell::ReadLedger(ab, pb)) => aa == ab && pa == pb,
        (Cell::Kb, Cell::Kb) => true,
        (Cell::Target(ta), Cell::Target(tb)) => ta == tb,
        _ => false,
    }
}

fn cells_overlap(xs: &[Cell], ys: &[Cell]) -> bool {
    xs.iter().any(|x| ys.iter().any(|y| cell_overlaps(x, y)))
}

fn path_matches_target(path: &str, target: &str) -> bool {
    let p = normalize_path(path);
    let t = normalize_path(target.strip_prefix("file:").unwrap_or(target));
    if p.is_empty() || t.is_empty() {
        return false;
    }
    if p == t {
        return true;
    }
    if t.ends_with(&format!("/{p}")) || p.ends_with(&format!("/{t}")) {
        return true;
    }
    // Directory target (e.g. `.writfold/rules` or `/repo/.writfold/rules`).
    p.starts_with(&format!("{t}/"))
        || t.ends_with("/.writfold/rules") && p.starts_with(".writfold/rules/")
}

fn writes_verdict(writer: &CallSpec, verdict_reads: &[String]) -> bool {
    verdict_reads
        .iter()
        .any(|target| writer_touches_target(writer, target))
}

fn writer_touches_target(writer: &CallSpec, target: &str) -> bool {
    if writer.uncontained {
        return true;
    }
    let lower = target.to_ascii_lowercase();
    if lower.contains("checkpoint.fresh") || lower.contains("ledger") {
        if writer.writes_freshness || writer.writes_kb || writer.writes_box {
            return true;
        }
        if let Some(read_path) = lower
            .strip_prefix("ledger:read:")
            .or_else(|| lower.strip_prefix("saw:file.read:"))
        {
            return writer.writes.iter().any(|c| match c {
                Cell::ReadLedger(_, p) | Cell::File(_, p) => path_matches_target(p, read_path),
                _ => false,
            });
        }
        return false;
    }
    if (lower.starts_with("kb:")
        || lower.contains(".writfold/rules")
        || lower.starts_with("policy:"))
        && writer.writes_kb
    {
        return true;
    }
    writer.writes.iter().any(|cell| match cell {
        Cell::TreeWhole(_) => true,
        Cell::File(_, path) => path_matches_target(path, target),
        Cell::Kb => lower.starts_with("kb:") || lower.contains(".writfold"),
        Cell::Target(name) => name == target,
        Cell::ReadLedger(_, path) => target
            .strip_prefix("read:")
            .or_else(|| target.strip_prefix("saw:file.read:"))
            .is_some_and(|wanted| path_matches_target(path, wanted)),
    })
}

fn normalize_path(path: &str) -> String {
    let trimmed = path.trim();
    trimmed
        .strip_prefix("./")
        .unwrap_or(trimmed)
        .trim_end_matches('/')
        .to_owned()
}

fn is_kb_read(subject: &str) -> bool {
    let first = subject.split_whitespace().next().unwrap_or("");
    matches!(
        first,
        "status"
            | "why"
            | "find"
            | "show"
            | "stale"
            | "check"
            | "delta"
            | "brief"
            | "impact"
            | "lint"
            | "export"
            | "policy"
            | "vocab"
            | "repos"
            | "catalog"
            | "reports"
            | "flow"
            | "context"
            | "paths"
    ) || subject.starts_with("plan show")
        || subject.starts_with("plan status")
        || subject.starts_with("deliver status")
}

/// Extract quoted JSON string values for `key` from compact JSON `args`.
fn extract_json_strings(args: &str, key: &str) -> Vec<String> {
    let needle = format!("\"{key}\":\"");
    let mut rest = args;
    let mut out = Vec::new();
    while let Some(pos) = rest.find(&needle) {
        let after = &rest[pos + needle.len()..];
        if let Some(end) = after.find('"') {
            let val = &after[..end];
            if !val.is_empty() {
                out.push(normalize_path(val));
            }
            rest = &after[end + 1..];
        } else {
            break;
        }
    }
    out
}

fn edit_paths(call: &Call) -> Vec<String> {
    let mut paths = Vec::new();
    let subj = normalize_path(&call.subject);
    if !subj.is_empty() && !subj.contains(' ') {
        paths.push(subj);
    }
    for key in ["path", "move", "to", "from"] {
        for p in extract_json_strings(&call.args, key) {
            if !paths.contains(&p) {
                paths.push(p);
            }
        }
    }
    paths
}

pub(super) fn classify(call: &Call, allowed: &Allowed, engine: &Engine) -> CallSpec {
    let tree = engine.tree_of(call.agent).unwrap_or(Tree::Shared);
    let uncontained = call.kind == Kind::Shell && allowed.holds(Act::Run, At::Guarded);
    let shell_writes = call.kind == Kind::Shell
        && call.tool != "task"
        && (uncontained || allowed.held.iter().any(|w| w.act == Act::Write));
    let whole_tree_write = matches!(
        call.kind,
        Kind::Commit | Kind::Worktree | Kind::Push | Kind::Forward
    ) || matches!(call.tool.as_str(), "adopt" | "merge");
    let writes_box = uncontained || shell_writes || whole_tree_write;
    let writes_tree = writes_box || call.kind == Kind::Write;
    let kb_mut = call.kind == Kind::Kb && !is_kb_read(&call.subject);
    let edit_writes_kb = call.kind == Kind::Write
        && edit_paths(call)
            .iter()
            .any(|p| p.starts_with(".writfold/") || p == ".writfold");
    let writes_kb = uncontained
        || matches!(call.kind, Kind::Deliver | Kind::Publish | Kind::Report)
        || kb_mut
        || edit_writes_kb;
    let serial = call.tool == "compose"
        || matches!(
            call.kind,
            Kind::Ask | Kind::Publish | Kind::Push | Kind::Deliver | Kind::Spawn | Kind::Mail
        );
    let writes_freshness = writes_tree || writes_kb;
    let (reads, writes) = call_cells(call, tree, writes_box, writes_kb);
    let verdict_reads = recheck::policy_stamps(engine, call)
        .into_iter()
        .map(|s| s.target)
        .collect();
    CallSpec {
        tree,
        writes_tree,
        writes_box,
        writes_kb,
        writes_freshness,
        uncontained,
        serial,
        is_compose: call.tool == "compose",
        reads,
        writes,
        verdict_reads,
    }
}

fn call_cells(
    call: &Call,
    tree: Tree,
    writes_box: bool,
    writes_kb: bool,
) -> (Vec<Cell>, Vec<Cell>) {
    let mut reads = Vec::new();
    let mut writes = Vec::new();
    match call.kind {
        Kind::Read if call.tool == "read" => {
            let p = normalize_path(&call.subject);
            reads.push(Cell::File(tree, p.clone()));
            writes.push(Cell::ReadLedger(call.agent, p));
        }
        Kind::Read => {
            reads.push(Cell::TreeWhole(tree));
        }
        Kind::Write if !writes_box => {
            let paths = edit_paths(call);
            if paths.is_empty() {
                reads.push(Cell::TreeWhole(tree));
                writes.push(Cell::TreeWhole(tree));
            } else {
                for p in paths {
                    reads.push(Cell::File(tree, p.clone()));
                    writes.push(Cell::File(tree, p));
                }
            }
            if writes_kb {
                writes.push(Cell::Kb);
            }
        }
        Kind::Shell if call.tool == "task" => {}
        Kind::Shell => {
            reads.push(Cell::TreeWhole(tree));
            if writes_box {
                writes.push(Cell::TreeWhole(tree));
            }
        }
        Kind::Kb => {
            reads.push(Cell::Kb);
            if writes_kb {
                writes.push(Cell::Kb);
            }
        }
        Kind::Skill => {
            reads.push(Cell::Kb);
            writes.push(Cell::Target(format!("skill:{}", call.subject)));
        }
        Kind::Report => {
            writes.push(Cell::Kb);
        }
        Kind::Commit | Kind::Worktree | Kind::Forward | Kind::Write => {
            reads.push(Cell::TreeWhole(tree));
            writes.push(Cell::TreeWhole(tree));
        }
        Kind::Deliver | Kind::Publish | Kind::Push => {
            reads.push(Cell::Kb);
            if writes_kb {
                writes.push(Cell::Kb);
            }
        }
        Kind::Web | Kind::Spawn | Kind::Mail | Kind::Ask => {}
    }
    (reads, writes)
}

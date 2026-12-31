//! `edit PATH` (#455, #535): `{"before": …, "after": …}` is one exact,
//! unique replacement in a file of the work tree, `{"edits": [{…}, …]}`
//! several as one all-or-nothing edit ([`many`]), and `{"create": "…"}` a
//! new file ([`create`]). Whether a replacement applies is the proved
//! `native::splice::batch::apply_all`: each `before` must occur exactly
//! once, wholly within bytes this session read (a partial read licenses
//! only the lines it returned), the session must have a recorded read of
//! the file at its present bytes and write generation, and nothing outside
//! the occurrences moves.
//!
//! A reserved place (`.git` at any depth, `.writfold/`, the KB) is never
//! edited: the proved `native::run::attribute` calls any change there a
//! violation, so the edit asks it before writing instead of after. Policy
//! and Git's own configuration cannot be rewritten through `edit`.
//!
//! The host's part, tested: the new bytes go to a temporary file beside the
//! target, synced, then renamed over it after the target's digest is
//! checked once more. That check narrows the window for a writer outside
//! the harness and cannot close it (`spec/HarnessEdit.tla`, `WindowLoss`),
//! so the work tree must have one writer: this session.
pub(in crate::tools) mod change;
pub(in crate::tools) mod create;
pub(in crate::tools) mod many;
mod op;
pub(crate) mod perform;
pub mod undo;

use super::beyond;
use super::landed;
use crate::seen::{Seen, digest};
use std::io::Write;
use std::path::{Path, PathBuf};
use writfold_core::native::run::violates;
use writfold_harness::claim::{Claimed, Claims};
use writfold_harness::id::AgentId;
use writfold_harness::tool::Allowed;
use writfold_harness::tool::{Call, Kind, Outcome, Status, Tool};
use writfold_harness::wants::Act;
use writfold_harness::wants::{Places, Wants};

pub struct Edit {
    pub tree: PathBuf,
    /// Where each child works (#526).
    pub trees: crate::trees::Trees,
    /// The work folders (#1293).
    pub work: crate::work::Folders,
    /// The KB's root: reserved, like `.git` and `.writfold/`.
    pub kb: PathBuf,
    pub seen: Seen,
    /// Session-local preimage retention for `/undo` and `edit {"undo": N}` (#1739).
    pub undo: undo::UndoStore,
}

pub(in crate::tools) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Write `bytes` beside `file`, sync, check the target is still `was`,
/// then rename over it. Temp file names both process id and call id (#989).
pub(in crate::tools) fn publish(
    claimed: &Claimed,
    call_id: u64,
    file: &Path,
    bytes: &[u8],
    was: &[u8],
) -> Result<(), String> {
    claimed.of(Act::Write)?;
    let dir = file.parent().ok_or("no parent directory")?;
    let name = file.file_name().ok_or("no file name")?.to_string_lossy();
    let temp = dir.join(format!(
        ".{name}.writfold-edit-{}-{call_id}",
        std::process::id()
    ));
    let written = (|| {
        // A new file only: a name that already exists (a link, say) is
        // never followed or truncated.
        let mut out = std::fs::File::create_new(&temp)?;
        out.write_all(bytes)?;
        out.sync_all()?;
        std::fs::set_permissions(&temp, std::fs::metadata(file)?.permissions())
    })();
    if let Err(why) = written {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort cleanup; the write error is reported"
        )]
        let _ = std::fs::remove_file(&temp);
        return Err(why.to_string());
    }
    let now = super::bytes_of(file).map_err(|why| why.to_string())?;
    if digest(&now) != was {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort cleanup; the conflict is reported"
        )]
        let _ = std::fs::remove_file(&temp);
        return Err(
            "the file changed while the edit was being written; nothing was replaced".into(),
        );
    }
    std::fs::rename(&temp, file).map_err(|why| why.to_string())?;
    std::fs::File::open(dir)
        .and_then(|dir| dir.sync_all())
        .map_err(|why| why.to_string())
}

impl Edit {
    /// What `subject` is judged in: the work folder it names a path in,
    /// else the agent's tree.
    fn root_of(&self, call: &Call, subject: &str) -> Result<PathBuf, String> {
        self.root_of_agent(call.agent, subject)
    }

    fn root_of_agent(&self, agent: AgentId, subject: &str) -> Result<PathBuf, String> {
        match self.work.named(subject) {
            Some(folder) => Ok(folder),
            None => self.trees.root(agent, &self.tree),
        }
    }

    /// Whether editing `subject` is `agent`'s first look at the file (#1584).
    fn needs_first_look(&self, agent: AgentId, subject: &str) -> bool {
        let Ok(root) = self.root_of_agent(agent, subject) else {
            return true;
        };
        let raw = Path::new(subject);
        let joined = if raw.is_absolute() {
            raw.to_path_buf()
        } else {
            root.join(raw)
        };
        let resolved = std::fs::canonicalize(&joined).unwrap_or(joined);
        self.seen.needs_first_look(agent, &resolved)
    }

    /// In a work folder a reserved place is judged over the whole path
    /// too, so no choice of folder moves it (#1293).
    fn kept_in_folder(&self, subject: &str, file: &std::path::Path, kb: &std::path::Path) -> bool {
        self.work.named(subject).is_some() && crate::work::reserved(file, &self.tree, kb)
    }

    /// The file an edit changes: in the tree or a work folder, or the one
    /// the call was permitted beyond them.
    fn file(&self, call: &Call, allowed: &Allowed, subject: &str) -> Result<Target, String> {
        let root = self.root_of(call, subject)?;
        if let Some(real) = beyond::held((call, allowed), Act::Write, (&root, subject)) {
            return self.beyond(call, subject, real);
        }
        let file =
            std::fs::canonicalize(root.join(subject)).map_err(|why| format!("{subject}: {why}"))?;
        let tree = std::fs::canonicalize(&root).map_err(|why| why.to_string())?;
        let regular = std::fs::metadata(&file).is_ok_and(|meta| meta.is_file());
        let Some(inside) = file.strip_prefix(&tree).ok().filter(|_| regular) else {
            return Err(format!("error: {subject} is not a file in the work tree"));
        };
        let own_kb = self.trees.kb_for(call.agent, &self.tree, &self.kb);
        let kb = std::fs::canonicalize(&own_kb).unwrap_or(own_kb);
        if crate::work::evidence(&file, &kb) {
            return Err(crate::work::evidence_refusal(subject));
        }
        // What the kernel would call this write once made.
        if violates(true, landed(inside, &tree, &kb))
            || self.kept_in_folder(subject, &file, &kb)
            || written_by_no_tool(&file)
        {
            return Err(reserved(subject));
        }
        Ok(Target {
            from: file.clone(),
            io: file.clone(),
            file,
            _held: None,
        })
    }

    /// The judged file beyond the trees, reached through its folder held
    /// open, so no link swapped in moves the write.
    fn beyond(&self, call: &Call, subject: &str, real: PathBuf) -> Result<Target, String> {
        let kb = self.trees.kb_for(call.agent, &self.tree, &self.kb);
        if crate::work::reserved(&real, &self.tree, &kb) || written_by_no_tool(&real) {
            return Err(reserved(subject));
        }
        if crate::work::evidence(&real, &kb) {
            return Err(crate::work::evidence_refusal(subject));
        }
        let (Some(parent), Some(name)) = (real.parent(), real.file_name()) else {
            return Err(format!("error: {subject} is not a file"));
        };
        let folder = beyond::open(parent).map_err(|why| format!("{subject}: {why}"))?;
        let io = beyond::through(&folder).join(name);
        if !io.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
            return Err(format!("error: {subject} is not a file"));
        }
        let checked = beyond::open(&real).map_err(|why| format!("{subject}: {why}"))?;
        Ok(Target {
            from: beyond::through(&checked),
            file: real,
            io,
            _held: Some((folder, checked)),
        })
    }
}

/// Whether `file` is in the operator's own folder.
fn written_by_no_tool(file: &std::path::Path) -> bool {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    crate::roots::own::inside(file, home.as_deref())
}

/// What an edit changes: the path the session knows the file by, the path
/// its text is read by, the path the change goes through, and what is held
/// open for those.
struct Target {
    file: PathBuf,
    from: PathBuf,
    io: PathBuf,
    _held: Option<(std::fs::File, std::fs::File)>,
}

impl Target {
    /// Where the write lands: beyond the trees, the name in the folder that
    /// is held open, as that folder is called now (#1002); else the file.
    fn lands(&self) -> PathBuf {
        let held = self._held.as_ref().and_then(|(folder, _)| {
            let at = std::fs::read_link(beyond::through(folder)).ok()?;
            Some(at.join(self.file.file_name()?))
        });
        held.unwrap_or_else(|| self.file.clone())
    }
}

fn reserved(subject: &str) -> String {
    format!(
        "refused: {subject} is in a reserved place (.git, .writfold/, the KB or ~/.config/writfold) that no tool writes; policy and KB records change through `kb` verbs or a person"
    )
}

impl Tool for Edit {
    fn name(&self) -> &'static str {
        "edit"
    }

    fn kind(&self) -> Kind {
        Kind::Write
    }

    fn effects(&self, agent: AgentId, want: &Call, places: &dyn Places) -> Result<Wants, String> {
        crate::tools::effects::edit_with(agent, want, places, &|subject| {
            self.needs_first_look(agent, subject)
        })
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, progress: &mut dyn FnMut(&str)) -> Outcome {
        let done = self.apply(call, claims);
        if done.status == Status::Ok {
            let args: serde_json::Value = serde_json::from_str(&call.args).unwrap_or_default();
            let line = (done.receipt.source.as_deref())
                .and_then(|source| source.rsplit_once("#L"))
                .and_then(|(_, line)| line.parse::<usize>().ok())
                .unwrap_or(1);
            let list: Vec<(String, String)> = match args["edits"].as_array() {
                Some(list) => list
                    .iter()
                    .map(|e| {
                        (
                            e["before"].as_str().unwrap_or_default().to_owned(),
                            e["after"].as_str().unwrap_or_default().to_owned(),
                        )
                    })
                    .collect(),
                None => args["before"]
                    .as_str()
                    .zip(args["after"].as_str())
                    .map(|(b, a)| vec![(b.to_owned(), a.to_owned())])
                    .unwrap_or_default(),
            };
            for (n, (before, after)) in list.iter().enumerate() {
                // A batch's report names each replacement's line.
                let at = format!("edit {} at line ", n.saturating_add(1));
                let line = done
                    .text
                    .lines()
                    .find_map(|row| row.strip_prefix(&at))
                    .and_then(|rest| rest.parse::<usize>().ok())
                    .unwrap_or(line);
                for row in numbered(before, after, line) {
                    progress(&row);
                }
            }
        } else {
            progress(&done.text);
        }
        done
    }
}

/// The replacement as the operator sees it: each row with its line number
/// and its sign, `92 - old` then `92 + new`. Rows that are the same at the
/// start and the end of both are not a change and are left out. The renderer counts nothing.
fn numbered(before: &str, after: &str, line: usize) -> Vec<String> {
    let (old, new): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let same =
        |pairs: &mut dyn Iterator<Item = (&&str, &&str)>| pairs.take_while(|(a, b)| a == b).count();
    let head = same(&mut old.iter().zip(&new));
    let most = old.len().min(new.len()).saturating_sub(head);
    let tail = same(&mut old.iter().rev().zip(new.iter().rev())).min(most);
    let rows = |all: &[&str], sign: &str| -> Vec<String> {
        let kept = all.len().saturating_sub(tail);
        (all.iter().enumerate().take(kept).skip(head))
            .map(|(at, row)| format!("{} {sign} {row}", line.saturating_add(at)))
            .collect()
    };
    let mut out = rows(&old, "-");
    out.extend(rows(&new, "+"));
    out
}

impl Edit {
    /// Undo the last recorded file change (or `target_call` if named) (#1739).
    pub fn undo_change(&self, target_call: Option<u64>) -> Result<String, String> {
        let host_call = Call {
            id: writfold_harness::id::CallId(0),
            agent: AgentId::MAIN,
            tool: "edit".into(),
            kind: Kind::Write,
            subject: "undo".into(),
            args: String::new(),
            net: false,
            shows: Vec::new(),
            commit: None,
        };
        let allowed = Allowed::host(vec![writfold_harness::wants::Want::tree(Act::Write)]);
        let claims = Claims::new(&host_call, &allowed, &writfold_harness::wants::Unread);
        let claimed = claims.act(writfold_harness::wants::Want::tree(Act::Write))?;
        self.undo.undo(&claimed, target_call, None, &self.seen)
    }

    fn apply(&self, call: &Call, claims: &Claims<'_>) -> Outcome {
        perform::dispatch(self, call, claims, true)
    }
}

#[cfg(test)]
mod tests;

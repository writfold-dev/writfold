//! Attempts at a gate, counted outside the process (#456). Before Core runs
//! a gate's command it appends an `attempt` line to
//! `<git-dir>/writfold/attempts/<run>.jsonl`; when the receipt is filed it
//! appends a `closed` line that names it. A process killed between the two
//! leaves an open attempt, which nothing in the process that died could
//! have recorded. The agent compares this ledger with its own journal
//! (`native::attempt`); the `writfold` CLI only writes it.
//!
//! One line is one `O_APPEND` write of under 4 KiB, so the CLI and an agent
//! running at once never interleave a line. A line starts with a newline,
//! so a fragment a killed writer left is a line of its own and never glues
//! to the next. A reader treats a line it cannot read, a torn last line
//! included, as an attempt still open: never as clean. Only the operator's
//! `void` line (see [`void`]) lets a ledger forget one.
use crate::workspace::Workspace;
use std::io::Write;
use std::path::{Path, PathBuf};

/// A line is kept under this many bytes (the pipe-atomic append size).
const LINE_MAX: usize = 4096 - 1;
/// Longest value of any field; longer text is cut.
const FIELD_MAX: usize = 400;

/// The ledger of `run`, when the KB is under Git.
pub fn path(ws: &Workspace, run: &str) -> Option<PathBuf> {
    let repo = ws.repo.as_ref()?;
    Some(
        repo.git_dir
            .join("writfold")
            .join("attempts")
            .join(format!("{run}.jsonl")),
    )
}

fn cut(text: &str) -> String {
    text.chars().take(FIELD_MAX).collect()
}

/// Append one whole line with one write.
fn append(path: &Path, line: &serde_json::Value) -> std::io::Result<()> {
    let mut text = String::from("\n");
    text.push_str(&line.to_string());
    text.push('\n');
    if text.len() > LINE_MAX {
        return Err(std::io::Error::other("an attempt line is over 4 KiB"));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)?;
    file.write_all(text.as_bytes())?;
    file.sync_data()
}

/// Record that `attempt` (a receipt's stem) of `gate` on `repo` is about to
/// run. An attempt that cannot be recorded is not run.
pub fn open(
    ws: &Workspace,
    run: &str,
    (gate, repo): (&str, &str),
    (attempt, receipt, by): (&str, &str, Option<&str>),
) -> Result<(), String> {
    let path = path(ws, run).ok_or("gates need a KB under Git")?;
    let line = serde_json::json!({"attempt": cut(attempt), "gate": cut(gate), "repo": cut(repo),
                                  "receipt": cut(receipt), "pid": std::process::id(),
                                  "by": by.map(cut)});
    append(&path, &line).map_err(|why| format!("the attempt could not be recorded: {why}"))
}

/// Record that `attempt` ended with `receipt` filed.
pub fn close(ws: &Workspace, run: &str, attempt: &str, receipt: &str) {
    if let Some(path) = path(ws, run) {
        let line = serde_json::json!({"closed": cut(attempt), "receipt": cut(receipt)});
        // A line that cannot be written leaves the attempt open, which
        // stops continuation and names itself; the gate's receipt is filed.
        append(&path, &line).unwrap_or_default();
    }
}

/// The operator's closing of an attempt (#456): as the one receipt it
/// filed, or as failed with nothing filed.
pub fn resolve(
    ws: &Workspace,
    run: &str,
    attempt: &str,
    filed: Option<&str>,
) -> Result<(), String> {
    let path = path(ws, run).ok_or("gates need a KB under Git")?;
    let line = match filed {
        Some(receipt) => {
            serde_json::json!({"closed": cut(attempt), "receipt": cut(receipt), "reconciled": true})
        }
        None => serde_json::json!({"closed": cut(attempt), "abandoned": true}),
    };
    append(&path, &line).map_err(|why| format!("the closing could not be recorded: {why}"))
}

/// The operator's forgetting of `count` unreadable lines of the ledger
/// (#456): the way out of a ledger a crash cut, taken only on the
/// operator's answer.
pub fn void(ws: &Workspace, run: &str, count: u64) -> Result<(), String> {
    let path = path(ws, run).ok_or("gates need a KB under Git")?;
    append(&path, &serde_json::json!({"void": count}))
        .map_err(|why| format!("the closing could not be recorded: {why}"))
}

/// The operator's accepting that `count` gate calls have no attempt line
/// in this session's records (#456): written to the session's own file.
pub fn forgive(ws: &Workspace, session: &str, count: u64) -> Result<(), String> {
    let path = path(ws, &format!("session-{session}")).ok_or("gates need a KB under Git")?;
    append(&path, &serde_json::json!({"gap": count}))
        .map_err(|why| format!("the closing could not be recorded: {why}"))
}

/// How one attempt stands.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum State {
    /// No filing, no closing.
    Open,
    /// Closed with this receipt filed.
    Filed(String),
    /// Closed by the operator as failed: nothing was filed for it.
    Abandoned,
}

/// One attempt of a gate.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Attempt {
    pub id: String,
    pub gate: String,
    pub repo: String,
    /// The call that asked for it, `<session>:<call>`, when an agent did.
    pub by: Option<String>,
    /// The receipt it will file (KB-root relative).
    pub receipt: String,
    pub state: State,
}

/// A run's ledger as it reads now.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Ledger {
    /// The file exists.
    pub present: bool,
    pub attempts: Vec<Attempt>,
    /// Lines that could not be read, a torn last line included: each is an
    /// attempt that cannot be told apart from an open one.
    pub unreadable: u64,
    /// Unreadable lines the operator forgot.
    pub voided: u64,
    /// Gate calls the operator accepted as having no attempt line.
    pub gaps: u64,
}

impl Ledger {
    /// Attempts that are open, and unreadable lines (counted open).
    pub fn open(&self) -> u64 {
        let open = self
            .attempts
            .iter()
            .filter(|a| a.state == State::Open)
            .count();
        u64::try_from(open)
            .unwrap_or(u64::MAX)
            .saturating_add(self.cut())
    }

    /// Unreadable lines still counted.
    pub fn cut(&self) -> u64 {
        self.unreadable.saturating_sub(self.voided)
    }

    /// Every attempt line the ledger holds, readable or not.
    pub fn count(&self) -> u64 {
        u64::try_from(self.attempts.len())
            .unwrap_or(u64::MAX)
            .saturating_add(self.cut())
    }

    /// The receipts closed attempts claim.
    pub fn claimed(&self) -> Vec<&str> {
        self.attempts
            .iter()
            .filter_map(|a| match &a.state {
                State::Filed(receipt) => Some(receipt.as_str()),
                _ => None,
            })
            .collect()
    }

    /// Open attempts of `gate` other than `except`, and unreadable lines:
    /// each could be the one whose receipt a search found.
    pub fn rivals(&self, gate: &str, except: &str) -> u64 {
        let others = self
            .attempts
            .iter()
            .filter(|a| a.state == State::Open && a.gate == gate && a.id != except)
            .count();
        u64::try_from(others)
            .unwrap_or(u64::MAX)
            .saturating_add(self.cut())
    }
}

/// Read the ledger of `run`. A missing file is not present; a file that
/// cannot be read is one unreadable line.
pub fn read(ws: &Workspace, run: &str) -> Ledger {
    let Some(path) = path(ws, run) else {
        return Ledger::default();
    };
    let bytes = match crate::files::bytes(&path) {
        Ok(bytes) => bytes,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ledger::default(),
        Err(_) => {
            return Ledger {
                present: true,
                attempts: Vec::new(),
                unreadable: 1,
                voided: 0,
                gaps: 0,
            };
        }
    };
    parse(&String::from_utf8_lossy(&bytes))
}

/// Every run's ledger, by run, in name order.
pub fn read_all(ws: &Workspace) -> Vec<(String, Ledger)> {
    let Some(repo) = ws.repo.as_ref() else {
        return Vec::new();
    };
    let dir = repo.git_dir.join("writfold").join("attempts");
    let mut runs: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".jsonl").map(str::to_owned)
        })
        .collect();
    runs.sort();
    runs.into_iter()
        .map(|run| {
            let ledger = read(ws, &run);
            (run, ledger)
        })
        .collect()
}

/// The ledger a text holds. A last line without its newline is torn.
pub fn parse(text: &str) -> Ledger {
    let mut ledger = Ledger {
        present: true,
        ..Ledger::default()
    };
    let whole = text.ends_with('\n');
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    for (at, line) in lines.iter().enumerate() {
        let torn = at + 1 == lines.len() && !whole;
        let value: Option<serde_json::Value> = serde_json::from_str(line).ok().filter(|_| !torn);
        let word = |v: &serde_json::Value, key: &str| v[key].as_str().map(str::to_owned);
        match value {
            Some(v) if v["attempt"].is_string() => ledger.attempts.push(Attempt {
                id: word(&v, "attempt").unwrap_or_default(),
                gate: word(&v, "gate").unwrap_or_default(),
                repo: word(&v, "repo").unwrap_or_default(),
                by: word(&v, "by"),
                receipt: word(&v, "receipt").unwrap_or_default(),
                state: State::Open,
            }),
            Some(v) if v["gap"].is_u64() => {
                ledger.gaps = ledger.gaps.saturating_add(v["gap"].as_u64().unwrap_or(0));
            }
            Some(v) if v["void"].is_u64() => {
                ledger.voided = ledger
                    .voided
                    .saturating_add(v["void"].as_u64().unwrap_or(0));
            }
            Some(v) if v["closed"].is_string() => {
                let id = word(&v, "closed").unwrap_or_default();
                let state = match word(&v, "receipt") {
                    Some(receipt) => State::Filed(receipt),
                    None => State::Abandoned,
                };
                match ledger.attempts.iter_mut().find(|a| a.id == id) {
                    Some(attempt) => attempt.state = state,
                    None => ledger.unreadable += 1,
                }
            }
            _ => ledger.unreadable += 1,
        }
    }
    ledger
}

#[cfg(test)]
mod tests;

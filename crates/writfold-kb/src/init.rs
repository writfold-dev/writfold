//! `kb init [DIR] [--example research-policy|delivery|agent|vocabulary|strict|learn] [--dry-run]`: the shortest
//! path from an ordinary directory to a KB. The one `kb` verb that needs
//! no KB. It creates `inventory/assets/.gitkeep` (the directory every verb
//! looks for) and, with `--example`, an editable example policy. Every
//! file is create-new: a path that exists is kept and listed, nothing is
//! overwritten, committed or recorded. No decision is made here.
use crate::emit::Output;
use crate::error::{KbError, Result};
use serde_json::json;
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// The marker every verb looks for.
const MARKER: &str = "inventory/assets/.gitkeep";

/// What `init` writes with `--example research-policy`: the bytes of
/// `fixtures/kb/research-policy/`, which are the user's after `init`.
const RESEARCH: [(&str, &str); 4] = [
    (
        ".writfold/gates/research.toml",
        include_str!("../../../fixtures/kb/research-policy/.writfold/gates/research.toml"),
    ),
    (
        ".writfold/gates/research.md",
        include_str!("../../../fixtures/kb/research-policy/.writfold/gates/research.md"),
    ),
    (
        ".writfold/plans/research.toml",
        include_str!("../../../fixtures/kb/research-policy/.writfold/plans/research.toml"),
    ),
    (
        ".writfold/plans/required.toml",
        include_str!("../../../fixtures/kb/research-policy/.writfold/plans/required.toml"),
    ),
];

/// One file of the delivery example, at the same path in the new KB.
macro_rules! example {
    ($path:literal) => {
        (
            $path,
            include_str!(concat!("../../../fixtures/kb/delivery-example/", $path)),
        )
    };
}

/// What `init` writes with `--example delivery`: the bytes of
/// `fixtures/kb/delivery-example/`, which are the user's after `init`.
const DELIVERY: [(&str, &str); 17] = [
    example!(".writfold/deliveries/deny-external.toml"),
    example!(".writfold/deliveries/deny-internal.toml"),
    example!(".writfold/deliveries/commit-message.toml"),
    example!(".writfold/deliveries/release-note.toml"),
    example!(".writfold/deliveries/prose-plain.toml"),
    example!(".writfold/deliveries/guard.toml"),
    example!(".writfold/gates/commit-format.toml"),
    example!(".writfold/gates/commit_format.sh"),
    example!(".writfold/plans/ship.toml"),
    example!(".writfold/deliveries/design-doc.toml"),
    example!(".writfold/deliveries/vale-house.toml"),
    example!(".writfold/vale/house/.vale.ini"),
    example!(".writfold/vale/house/styles/House/Hedges.yml"),
    example!(".writfold/vale/house/styles/House/Placeholders.yml"),
    example!(".writfold/vale/house/styles/House/Terms.yml"),
    example!(".writfold/vale/house/styles/House/SentenceLength.yml"),
    example!(".writfold/vale/house/styles/House/Headings.yml"),
];

/// One file of the agent example (#151), at the same path in the new KB.
macro_rules! agent {
    ($path:literal) => {
        (
            $path,
            include_str!(concat!("../../../fixtures/kb/agent-review/", $path)),
        )
    };
}

/// What `init` writes with `--example agent`: the bytes of
/// `fixtures/kb/agent-review/`, which are the user's after `init`.
const AGENT: [(&str, &str); 8] = [
    agent!(".writfold/tools/repo.read.toml"),
    agent!(".writfold/tools/git.diff.toml"),
    agent!(".writfold/skills/verify-claims.toml"),
    agent!(".writfold/skills/summarise.toml"),
    agent!(".writfold/skills/summarise.md"),
    agent!(".writfold/agents/reviewer.toml"),
    agent!(".writfold/plans/claims-review.toml"),
    agent!(".writfold/deliveries/claims-report.toml"),
];

/// One file of the vocabulary example (#279), at the same path in the new KB.
macro_rules! vocabulary {
    ($path:literal) => {
        (
            $path,
            include_str!(concat!("../../../fixtures/kb/vocabulary-example/", $path)),
        )
    };
}

/// What `init` writes with `--example vocabulary`: the bytes of
/// `fixtures/kb/vocabulary-example/`, which are the user's after `init`.
const VOCABULARY: [(&str, &str); 2] = [
    vocabulary!(".writfold/vocabulary/vocabulary.vocab"),
    // A Git forge colours `.vocab` files as Alloy (#1816).
    vocabulary!(".gitattributes"),
];

/// One file of the strict example (#394), at the same path in the new KB.
macro_rules! strict {
    ($path:literal) => {
        (
            $path,
            include_str!(concat!("../../../fixtures/kb/strict/", $path)),
        )
    };
}

/// What `init` writes with `--example strict`: a policy that leaves
/// nothing open (`kb policy` prints `left_open=0`), each mechanism in its
/// soak form where it has one.
const STRICT: [(&str, &str); 8] = [
    strict!(".writfold/deliveries/guard.toml"),
    strict!(".writfold/guards.toml"),
    strict!(".writfold/runs.toml"),
    strict!(".writfold/gates/review.toml"),
    strict!(".writfold/guards/publish-before-stop.toml"),
    strict!(".writfold/guards/commit-needs-gates.toml"),
    strict!(".writfold/guards/no-self-waiver.toml"),
    strict!(".writfold/guards/no-self-not-applicable.toml"),
];

/// One file of the starter `learn` flow example (#1888), at the same path in
/// the new KB.
macro_rules! learn {
    ($path:literal) => {
        (
            $path,
            include_str!(concat!("../../../fixtures/kb/learn/", $path)),
        )
    };
}

/// What `init` writes with `--example learn`: the starter `flow learn` with its
/// two skills (`grow-kb`, `reflect`) and two gates (`findings-have-sources`,
/// `reflection-written`), all ordinary files to edit or delete.
const LEARN: [(&str, &str); 9] = [
    learn!(".writfold/flows/learn.toml"),
    learn!(".writfold/skills/grow-kb.toml"),
    learn!(".writfold/skills/grow-kb.md"),
    learn!(".writfold/skills/reflect.toml"),
    learn!(".writfold/skills/reflect.md"),
    learn!(".writfold/gates/findings-have-sources.toml"),
    learn!(".writfold/gates/findings-have-sources.sh"),
    learn!(".writfold/gates/reflection-written.toml"),
    learn!(".writfold/gates/reflection-written.sh"),
];

/// The examples `--example` names.
pub const EXAMPLES: [&str; 6] = [
    "research-policy",
    "delivery",
    "agent",
    "vocabulary",
    "strict",
    "learn",
];

/// `kb init`'s arguments.
#[derive(Clone, Debug, Default)]
pub struct Init {
    pub dir: Option<PathBuf>,
    pub example: Option<String>,
    pub dry_run: bool,
}

/// The files `init` would write, in order.
fn plan(example: Option<&str>) -> Result<Vec<(&'static str, &'static str)>> {
    let mut files = vec![(MARKER, "")];
    match example {
        None => {}
        Some("research-policy") => files.extend(RESEARCH),
        Some("delivery") => files.extend(DELIVERY),
        Some("agent") => files.extend(AGENT),
        Some("vocabulary") => files.extend(VOCABULARY),
        Some("strict") => files.extend(STRICT),
        Some("learn") => files.extend(LEARN),
        Some(other) => {
            return Err(KbError::Usage(format!(
                "unknown example {other}; known: {}",
                EXAMPLES.join(", ")
            )));
        }
    }
    Ok(files)
}

/// What a KB made new in a repository of its own says (#1724, #1783).
const EACH_WRITE: &str = "schema = \"writfold-kb/1\"\ncommit = \"each-write\"\nproposals = \"tracked\"\npush = \"never\"\n";

/// Whether `dir` is the top of a repository with no commit and no file: the
/// KB made there has the repository to itself.
fn fresh_repository(dir: &Path) -> bool {
    let git = dir.join(".git");
    let alone = std::fs::read_dir(dir).is_ok_and(|entries| {
        entries
            .filter_map(std::result::Result::ok)
            .all(|entry| entry.file_name() == ".git")
    });
    let commits = git.join("packed-refs").exists()
        || std::fs::read_dir(git.join("refs/heads")).is_ok_and(|mut refs| refs.next().is_some());
    git.is_dir() && alone && !commits
}

/// Commit what `init` made, and what to say of it.
fn commit(root: &Path, cwd: &Path, files: &[(&str, &str)]) -> Result<Vec<String>> {
    let ws = crate::workspace::discover(Some(root), cwd)?;
    let ops: Vec<crate::write::Op> = (files.iter())
        .map(|(path, text)| crate::write::Op::Create {
            path: (*path).to_owned(),
            bytes: text.as_bytes().to_vec(),
        })
        .collect();
    crate::write::commit::made(&ws, "init", &ops)?;
    Ok(ws.trace().commits.clone())
}

/// The nearest KB strictly above `dir`, if any.
fn enclosing(dir: &Path) -> Option<PathBuf> {
    dir.ancestors()
        .skip(1)
        .find(|d| d.join("inventory").join("assets").is_dir())
        .map(Path::to_path_buf)
}

/// Write `text` to `path` only if nothing is there: `Ok(true)` written,
/// `Ok(false)` kept.
fn create_new(path: &Path, text: &str) -> Result<bool> {
    if path.symlink_metadata().is_ok() {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
    {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    Ok(true)
}

/// Run `init` in `cwd`.
pub fn execute(init: &Init, cwd: &Path, json: bool) -> Result<Output> {
    let mut files = plan(init.example.as_deref())?;
    let dir = match &init.dir {
        Some(d) => cwd.join(d),
        None => cwd.to_path_buf(),
    };
    if !init.dry_run {
        std::fs::create_dir_all(&dir)?;
    }
    let real = std::fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
    if let Some(root) = enclosing(&real) {
        return Ok(refused(&real, &root, json));
    }
    let fresh = fresh_repository(&real);
    if fresh {
        files.push((crate::write::commit::SETTING, EACH_WRITE));
    }
    let mut rows: Vec<(&str, bool)> = Vec::new();
    for (path, text) in &files {
        let target = real.join(path);
        let wrote = match init.dry_run {
            true => target.symlink_metadata().is_err(),
            false => create_new(&target, text)?,
        };
        rows.push((path, wrote));
    }
    let commits = match fresh && !init.dry_run {
        true => commit(&real, cwd, &files)?,
        false => Vec::new(),
    };
    Ok(render(&rows, init, json, commits))
}

fn refused(dir: &Path, root: &Path, json: bool) -> Output {
    let text = format!(
        "refused: {} is inside the KB at {}; run init there, or pass --kb",
        dir.display(),
        root.display()
    );
    let text = match json {
        true => format!(
            "{}\n",
            json!({"writfold_kb": 1, "verb": "init", "rows": [], "notes": [text],
                   "trailer": {"coverage": "complete", "answer": "refused"}})
        ),
        false => format!("# note: {text}\n# coverage=complete answer=refused\n"),
    };
    Output {
        text,
        exit: 3,
        report: None,
        shown: None,
        drawn: None,
    }
}

fn notes(init: &Init, commits: Vec<String>) -> Vec<String> {
    let mut notes = Vec::new();
    match init.example.as_deref() {
        Some("delivery") => notes.push("the delivery modes, deny lists, guard routes and plan are an example: these files are yours to edit or delete, and the built-in modes are unchanged".to_owned()),
        Some("vocabulary") => notes.push("the kinds, relations and lifecycle are an example: these files are yours to edit or delete; delete the directory and nothing is judged again".to_owned()),
        Some("learn") => notes.push("the learn flow, skills and gates are an example: these files are yours to edit or delete, and Writfold reads only what they say".to_owned()),
        Some(_) => notes.push("the research policy is an example: these files are yours to edit or delete, and Writfold reads only what they say".to_owned()),
        None => {}
    }
    if init.dry_run {
        notes.push("dry run: nothing was written".to_owned());
    }
    notes.push(
        "next: writfold kb checkpoint --new-run --project NAME --task TEXT --note TEXT".to_owned(),
    );
    match commits.is_empty() {
        true => notes.push("written to the work tree; commit it to share it".to_owned()),
        false => notes.extend(commits),
    }
    notes
}

fn render(rows: &[(&str, bool)], init: &Init, json: bool, commits: Vec<String>) -> Output {
    let wrote = rows.iter().filter(|(_, w)| *w).count();
    let kept = rows.len() - wrote;
    let notes = notes(init, commits);
    let text = if json {
        let rows: Vec<serde_json::Value> = (rows.iter())
            .map(|(path, w)| {
                json!({"kind": "init", "id": path, "status": if *w { "wrote" } else { "kept" },
                       "text": "", "path": path, "line": null, "flags": [], "more": [],
                       "section": null})
            })
            .collect();
        let body = json!({"writfold_kb": 1, "verb": "init", "rows": rows, "notes": notes,
            "trailer": {"coverage": "complete", "wrote": wrote, "kept": kept,
                        "dry_run": init.dry_run}});
        format!("{body}\n")
    } else {
        let mut text = String::new();
        for (path, w) in rows {
            match w {
                true => text.push_str(&format!("wrote {path}\n")),
                false => text.push_str(&format!("kept  {path} (exists; not changed)\n")),
            }
        }
        for note in &notes {
            text.push_str(&format!("# note: {note}\n"));
        }
        let dry = init.dry_run;
        text.push_str(&format!(
            "# coverage=complete wrote={wrote} kept={kept} dry_run={dry}\n"
        ));
        text
    };
    Output {
        text,
        exit: 0,
        report: None,
        shown: None,
        drawn: None,
    }
}

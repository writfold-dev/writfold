//! A synthetic world for KB tests: the invented fixture KB committed to a
//! fresh repository, and a companion code repository whose history
//! exercises every citation verdict. Authors, committers and dates are
//! fixed, so commit IDs (and so outputs) are stable.
#![allow(
    dead_code,
    reason = "shared by several test binaries; each one uses only part of it"
)]
pub mod edits;
pub mod foreign;
pub mod form;
pub mod index;
pub mod sibling;
pub mod view;
pub mod vocab;
pub mod vocab_mistakes;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::Command;
use writfold_kb::{Request, Verb};
use writfold_sources::citations::normalize_span;

pub type TestResult<T = ()> = Result<T, Box<dyn Error>>;

/// A done event records the random suffix of the receipt it cites, so
/// the exact parent hash is dynamic too. Require the full wire spelling.
pub fn stable_parent(text: &str) -> TestResult<String> {
    let re = regex::Regex::new(r#"(parent=|"parent":")sha256:[0-9a-f]{64}\b"#)?;
    let out = re.replace_all(text, "${1}sha256:<PARENT>");
    let ev = regex::Regex::new(r"((?:done|skip)-[A-Za-z0-9._~-]+)~[0-9a-f]{8}\.json")?;
    Ok(ev.replace_all(&out, "${1}~XXXXXXXX.json").into_owned())
}

/// 2026-11-11T00:00:00Z, the fixed clock of every test.
pub const NOW: i64 = 1_794_355_200;

pub struct World {
    pub base: PathBuf,
    pub kb: PathBuf,
    pub code: PathBuf,
    /// Removes `base` when the world is dropped, also on a panic. A world
    /// nested inside another has none: its parent removes it.
    pub dir: Option<writfold_runtime::testdir::Dir>,
}

pub fn git(dir: &Path, args: &[&str]) -> TestResult<String> {
    let output = Command::new("git")
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
        .env("GIT_COMMITTER_NAME", "Fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
        .env("GIT_AUTHOR_DATE", "2026-11-05T12:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-11-05T12:00:00Z")
        .args([
            "-c",
            "init.defaultBranch=main",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()?;
    if !output.status.success() {
        return Err(format!("git {args:?}: {}", String::from_utf8_lossy(&output.stderr)).into());
    }
    Ok(String::from_utf8(output.stdout)?.trim_end().to_owned())
}

fn write(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

const LEDGER: &str = "// ledger writes\npub fn write(rows: &[Row]) {\n    for row in rows {\n        append(row);\n    }\n}\n";
const BATCH: &str = "pub fn batch(rows: Vec<Row>) -> Vec<Vec<Row>> {\n    rows.chunks(500)\n        .map(<[Row]>::to_vec)\n        .collect()\n}\n";
const RETRY: &str = "pub fn retry() {\n    let attempts = 3;\n    backoff(attempts);\n}\n";
const LEGACY: &str = "pub fn legacy() {}\npub fn old() {}\n";
const DB: &str = "pub struct Db;\nimpl Db {\n    pub fn open() -> Self { Db }\n}\n";

/// The code repository: one commit cited by the KB, then one that shifts,
/// edits, deletes and renames. Returns the cited commit.
fn code_repo(dir: &Path) -> TestResult<String> {
    std::fs::create_dir_all(dir)?;
    git(dir, &["init", "-q"])?;
    for (path, text) in [
        ("src/ledger.rs", LEDGER),
        ("src/batch.rs", BATCH),
        ("src/retry.rs", RETRY),
        ("src/legacy.rs", LEGACY),
        ("src/db.rs", DB),
    ] {
        write(&dir.join(path), text)?;
    }
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", "first"])?;
    let cited = git(dir, &["rev-parse", "HEAD"])?;
    write(
        &dir.join("src/batch.rs"),
        &format!("// batching\n// limit 500\n\n{BATCH}"),
    )?;
    write(&dir.join("src/retry.rs"), &RETRY.replace("3", "5"))?;
    std::fs::remove_file(dir.join("src/legacy.rs"))?;
    std::fs::create_dir_all(dir.join("src/store"))?;
    std::fs::rename(dir.join("src/db.rs"), dir.join("src/store/db.rs"))?;
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-q", "-m", "second"])?;
    Ok(cited)
}

/// Fill `{{REV}}`, `{{BLOB:path}}` and `{{SPAN:path:a-b}}` from the cited
/// commit of the code repository.
fn fill(text: &str, code: &Path, rev: &str) -> TestResult<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let end = rest[start..].find("}}").ok_or("unclosed placeholder")? + start;
        let key = &rest[start + 2..end];
        let value = if key == "REV" {
            rev.to_owned()
        } else if let Some(path) = key.strip_prefix("BLOB:") {
            git(code, &["rev-parse", &format!("{rev}:{path}")])?
        } else if let Some(spec) = key.strip_prefix("SPAN:") {
            let (path, range) = spec.rsplit_once(':').ok_or("span placeholder")?;
            let (a, b) = range.split_once('-').ok_or("span range")?;
            let (a, b): (usize, usize) = (a.parse()?, b.parse()?);
            let content = git(code, &["show", &format!("{rev}:{path}")])?;
            let lines: Vec<&str> = content.lines().skip(a - 1).take(b - a + 1).collect();
            normalize_span(&lines)
        } else {
            return Err(format!("unknown placeholder {key}").into());
        };
        out.push_str(&value);
        rest = &rest[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

fn copy_tree(from: &Path, to: &Path, code: &Path, rev: &str) -> TestResult {
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target, code, rev)?;
        } else {
            write(
                &target,
                &fill(&std::fs::read_to_string(entry.path())?, code, rev)?,
            )?;
        }
    }
    Ok(())
}

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/kb")
        .join(name)
}

/// The length every world's path is padded to. Some output is cut to a
/// budget counted in tokens, and a path is part of it: a longer temp
/// directory would cut a different row. With a world path of this length
/// whatever `TMPDIR` is (up to this length), the output is the same.
const WORLD_PATH: usize = 48;

/// `dir`, or a directory inside it that makes the path `WORLD_PATH` long.
fn padded(dir: &Path) -> PathBuf {
    let have = dir.as_os_str().len();
    // One separator and at least one letter of padding.
    match WORLD_PATH.checked_sub(have + 1) {
        Some(pad) if pad > 0 => dir.join("w".repeat(pad)),
        _ => dir.to_path_buf(),
    }
}

/// A fresh world; `overlays` are extra fixture trees copied over `basic`.
pub fn world(overlays: &[&str]) -> TestResult<World> {
    let dir = writfold_runtime::testdir::Dir::new("kb")?;
    let base = padded(dir.path());
    let (kb, code) = (base.join("kb"), base.join("demo-service"));
    let rev = code_repo(&code)?;
    for name in std::iter::once("basic").chain(overlays.iter().copied()) {
        copy_tree(&fixture(name), &kb, &code, &rev)?;
    }
    git(&kb, &["init", "-q"])?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "fixture KB"])?;
    let map = kb.join(".git/writfold/repos");
    write(
        &map,
        &format!("# local repository map\ndemo-service {}\n", code.display()),
    )?;
    Ok(World {
        base: std::fs::canonicalize(&base)?,
        kb: std::fs::canonicalize(&kb)?,
        code,
        dir: Some(dir),
    })
}

/// A fresh world with its index built, for a test of a hook: a hook builds
/// no index (#1226), and a guard rule without one cannot read its facts.
pub fn ready() -> TestResult<World> {
    let w = world(&[])?;
    indexed(&w)?;
    Ok(w)
}

/// Build the index before a test calls the `session-start` hook (#1101):
/// the hook waits only so long for the brief, and a first build can pass
/// that on a busy disk. The limit itself is tested through the binary
/// (`apps/writfold/tests/kb_hook.rs`).
pub fn indexed(w: &World) -> TestResult {
    w.run(&w.request(Verb::IndexRebuild))?;
    Ok(())
}

/// Take the KB's current run in the code repository, as `resume --here`
/// there does: no asset names that repository, so a session in it does not
/// take the shared pointer's run by itself (#1582).
pub fn sits_in_code(w: &World) -> TestResult {
    let state = w.kb.join(".git/writfold");
    let Ok(current) = std::fs::read_to_string(state.join("current-run")) else {
        return Ok(());
    };
    let ws = writfold_kb::workspace::discover(Some(&w.kb), &w.code)?;
    let seat = writfold_kb::seat::Seat::at(&ws, None, &w.code);
    writfold_kb::seat::make_current(&state, &seat, current.trim())?;
    Ok(())
}

impl World {
    /// The index file the KB's pointer names now (#1226): each rebuild has
    /// a file of its own, so a test that rebuilds asks again.
    pub fn index(&self) -> TestResult<PathBuf> {
        let dir = self.kb.join(".git/writfold");
        let pointer = std::fs::read_dir(&dir)?
            .flatten()
            .map(|e| e.path())
            .find(|p| p.extension().is_some_and(|e| e == "current"))
            .ok_or_else(|| format!("no index pointer in {}", dir.display()))?;
        Ok(dir.join(std::fs::read_to_string(pointer)?.trim_end()))
    }

    pub fn request(&self, verb: Verb) -> Request {
        Request {
            verb,
            kb: Some(self.kb.clone()),
            cwd: self.base.clone(),
            budget: writfold_kb::DEFAULT_BUDGET,
            cursor: None,
            json: false,
            now: Some(NOW),
            probe: writfold_kb::write::no_probe,
            contain: Default::default(),
        }
    }

    /// A request witnessed as typed by the operator (`Door::Agent` + `Witness::Typed`).
    pub fn operator_request(&self, verb: Verb) -> Request {
        let mut req = self.request(verb);
        req.contain.door = writfold_kb::gate::contain::Door::Agent;
        req.contain.witness = Some(writfold_kb::workspace::HostWitness {
            witness: writfold_core::author::Witness::Typed,
            session: None,
            agent: None,
            model: None,
        });
        req
    }

    /// Run, and return the output with this world's paths made stable.
    pub fn run(&self, request: &Request) -> TestResult<(String, u8)> {
        let output = writfold_kb::run(request)?;
        let text = output
            .text
            .replace(&self.base.display().to_string(), "<WORLD>");
        // Each rebuild of the index is a file of its own (#1226).
        let generation =
            regex::Regex::new(r"(kb-index-[0-9a-f]{12}-[0-9a-f]{8})\.[0-9a-f]+-\d+-\d+\.sqlite")?;
        let text = generation
            .replace_all(&text, "${1}.<GEN>.sqlite")
            .into_owned();
        Ok((text, output.exit))
    }
}

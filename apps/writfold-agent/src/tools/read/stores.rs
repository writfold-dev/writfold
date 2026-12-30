//! Store loaders for `git:REV:PATH` and `kb:ID` read addresses (#1743).
//!
//! `git:REV:PATH` reads directly from the repository object store through the
//! host's single Git start (`start::operator` with `Does::Reads`): hooks and
//! filters stay inert, and the work tree is never walked.
//! `kb:ID` queries `writfold-kb` in process, matching `kb context ID`.
use super::Pins;
use super::bound;
use std::io::Read as _;
use std::path::Path;
use std::process::Stdio;
use writfold_harness::claim::Claimed;
use writfold_harness::wants::Act;
use writfold_runtime::git::start::{self, Does};

/// Read a blob or folder listing at `rev:path` using one Git start with hooks
/// and filters inert.
pub(super) fn load_git(
    claimed: &Claimed<'_>,
    pins: &Pins,
    tree: &Path,
    subject: &str,
    (rev, path, folder): (&str, &str, bool),
    (most, cut): (u64, &'static str),
) -> Result<(Vec<u8>, Option<&'static str>), String> {
    claimed.of(Act::Read)?;
    let spec = format!("{rev}:{path}");
    if folder {
        return load_git_folder(claimed, pins, tree, subject, &spec).map(|bytes| (bytes, None));
    }
    load_git_blob(claimed, pins, tree, subject, &spec, (most, cut))
}

fn load_git_folder(
    claimed: &Claimed<'_>,
    pins: &Pins,
    tree: &Path,
    subject: &str,
    spec: &str,
) -> Result<Vec<u8>, String> {
    claimed.of(Act::Read)?;
    let mut cmd = start::operator(tree, Does::Reads, "ls-tree")
        .map_err(|why| format!("error: {subject}: {why}"))?;
    cmd.setting("core.quotepath", "false")
        .args(["-z", "--format=%(objecttype) %(path)", spec]);
    pins.note_git();
    let out = cmd
        .output()
        .map_err(|why| format!("error: {subject}: {why}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("error: {subject}: {}", stderr.trim()));
    }
    let mut entries: Vec<String> = out
        .stdout
        .split(|byte| *byte == b'\0')
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let text = String::from_utf8_lossy(entry);
            match text.split_once(' ') {
                Some(("tree", name)) => format!("{name}/"),
                Some((_, name)) => name.to_owned(),
                None => text.into_owned(),
            }
        })
        .collect();
    entries.sort();
    let mut body = entries.join("\n");
    if !body.is_empty() {
        body.push('\n');
    }
    Ok(body.into_bytes())
}

fn load_git_blob(
    claimed: &Claimed<'_>,
    pins: &Pins,
    tree: &Path,
    subject: &str,
    spec: &str,
    (most, cut): (u64, &'static str),
) -> Result<(Vec<u8>, Option<&'static str>), String> {
    claimed.of(Act::Read)?;
    let mut cmd = start::operator(tree, Does::Reads, "cat-file")
        .map_err(|why| format!("error: {subject}: {why}"))?;
    cmd.args(["blob", spec])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    pins.note_git();
    let mut child = cmd
        .spawn()
        .map_err(|why| format!("error: {subject}: {why}"))?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(|| format!("error: {subject}: git produced no output stream"))?;
    let mut stderr = child.stderr.take();
    let (bytes, more) =
        bound::start_of(&mut stdout, most).map_err(|why| format!("error: {subject}: {why}"))?;
    drop(stdout);
    if more {
        let _ = child.kill();
        let _ = child.wait();
        return Ok((bytes, Some(cut)));
    }
    let mut err_buf = Vec::new();
    if let Some(err_stream) = stderr.as_mut() {
        let _ = err_stream.take(4096).read_to_end(&mut err_buf);
    }
    let status = child
        .wait()
        .map_err(|why| format!("error: {subject}: {why}"))?;
    if !status.success() {
        let msg = String::from_utf8_lossy(&err_buf);
        let msg = msg.trim();
        let detail = if msg.is_empty() {
            "blob not found at that revision"
        } else {
            msg
        };
        return Err(format!(
            "error: {subject}: {detail}; next: check the revision and path (append '/' to list a folder)"
        ));
    }
    Ok((bytes, None))
}

/// Read a KB record in process, returning what `kb context ID` emits.
pub(super) fn load_kb(
    claimed: &Claimed<'_>,
    kb: &Path,
    tree: &Path,
    id: &str,
) -> Result<Vec<u8>, String> {
    claimed.of(Act::Kb)?;
    let words = vec!["context".to_owned(), id.to_owned()];
    let mut request = match writfold_app::kb::args::parse(&words, tree.to_path_buf()) {
        writfold_app::kb::args::Parsed::Request(req) => req,
        writfold_app::kb::args::Parsed::Refused(err) => {
            return Err(format!("error: kb:{id}: {err}"));
        }
        writfold_app::kb::args::Parsed::Usage(why) => {
            return Err(format!("error: kb:{id}: {why}"));
        }
        writfold_app::kb::args::Parsed::Help(text) => {
            return Err(format!("error: kb:{id}: {text}"));
        }
    };
    request.kb = Some(kb.to_path_buf());
    let out = writfold_kb::run(&request).map_err(|err| format!("error: kb:{id}: {err}"))?;
    if out.exit != 0 {
        return Err(format!("error: kb:{id}: {}", out.text.trim_end()));
    }
    Ok(out.text.into_bytes())
}

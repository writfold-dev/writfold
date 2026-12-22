//! What the operator looks at from the prompt: `/diff` (#856) and `/kb`
//! (#857). The host reads, on a thread of its own, so it answers while a
//! turn runs. Nothing here reaches a model, a ledger or the journal.
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use writfold_kb::{Verb, delta::DeltaVerb, gate::GateVerb, plan::PlanVerb};

/// The most rows a look holds; the rest is counted.
const ROWS: usize = 2_000;
/// The most of Git's output that is read.
const BYTES: u64 = 16 << 20;
/// An untracked file larger than this is named and not shown.
const SHOWN: u64 = 64 << 10;

/// The diff: no program of the repository's, and no context lines. A dirty
/// submodule is not looked into: Git would run there with its settings.
const DIFF: [&str; 11] = [
    "diff",
    "--no-ext-diff",
    "--no-textconv",
    "--no-color",
    "--submodule=short",
    "--ignore-submodules=dirty",
    "--find-renames",
    "--src-prefix=a/",
    "--dst-prefix=b/",
    "--unified=0",
    "HEAD",
];

/// Text for the pager. A row `92 + text` is an added line, `92 - text` a
/// removed one, as an edit's result writes them.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Sheet {
    /// The word the pager's last row begins with.
    pub name: &'static str,
    pub title: String,
    pub rows: Vec<String>,
}

/// Git's standard output in `top`, or the first line it said when it
/// failed. No program that a file of the work tree can select is run.
fn git(top: &Path, args: &[&str]) -> Result<String, String> {
    let mut child = Command::new("git")
        .arg("--no-optional-locks")
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(["-c", "core.quotePath=false"])
        .arg("-C")
        .arg(top)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|why| format!("cannot run git: {why}"))?;
    let mut said = Vec::new();
    if let Some(out) = child.stdout.take() {
        // What is past the bound is left: Git ends on the closed pipe.
        out.take(BYTES)
            .read_to_end(&mut said)
            .map_err(|why| format!("git: {why}"))?;
    }
    let done = child
        .wait_with_output()
        .map_err(|why| format!("git: {why}"))?;
    let whole = u64::try_from(said.len()).unwrap_or(BYTES) < BYTES;
    if whole && !done.status.success() {
        let why = String::from_utf8_lossy(&done.stderr);
        return Err(why.lines().next().unwrap_or("git failed").to_owned());
    }
    Ok(String::from_utf8_lossy(&said).into_owned())
}

/// The rows of a diff with no context lines, and what they count.
#[derive(Default)]
struct Rows {
    rows: Vec<String>,
    files: usize,
    added: usize,
    removed: usize,
}

impl Rows {
    fn file(&mut self, name: &str) {
        self.files = self.files.saturating_add(1);
        self.rows.extend([String::new(), name.to_owned()]);
    }

    fn line(&mut self, number: usize, sign: char, text: &str) {
        match sign {
            '+' => self.added = self.added.saturating_add(1),
            _ => self.removed = self.removed.saturating_add(1),
        }
        self.rows
            .push(format!("{number} {sign} {}", text.replace('\t', "    ")));
    }
}

/// `-12,3` of a hunk's header: where it starts and how many lines it has.
fn range(text: &str) -> Option<(usize, usize)> {
    let text = text.get(1..)?;
    match text.split_once(',') {
        Some((at, count)) => Some((at.parse().ok()?, count.parse().ok()?)),
        None => Some((text.parse().ok()?, 1)),
    }
}

/// What a file's header lines say it is called: `a → b` for a rename.
fn named(head: &[&str]) -> String {
    let find = |word: &str| head.iter().find_map(|line| line.strip_prefix(word));
    let side = |word: &str| find(word).map(|name| name.trim_end_matches('\t'));
    if let (Some(from), Some(to)) = (find("rename from "), find("rename to ")) {
        return format!("{from} → {to}");
    }
    let (old, new) = (side("--- a/"), side("+++ b/"));
    match (old, new) {
        (_, Some(new)) if find("new file mode").is_some() => format!("{new} · new"),
        (_, Some(new)) => new.to_owned(),
        (Some(old), None) => format!("{old} · deleted"),
        // An empty or binary file, or a change of mode, has neither.
        (None, None) => {
            let both = find("diff --git a/").unwrap_or("a file");
            let name = both.split_once(" b/").map_or(both, |(name, _)| name);
            let how = [
                ("new file mode", " · new"),
                ("deleted file mode", " · deleted"),
                ("Binary files", " · binary"),
                ("old mode", " · its mode"),
            ];
            let how = how.iter().find(|(word, _)| find(word).is_some());
            format!("{name}{}", how.map_or("", |(_, said)| said))
        }
    }
}

/// Read `git diff --unified=0`. A hunk says how many lines it has, so a
/// changed line that looks like a header is still a line.
fn parse(text: &str) -> Rows {
    let mut out = Rows::default();
    let mut head: Vec<&str> = Vec::new();
    let (mut old, mut new) = ((0_usize, 0_usize), (0_usize, 0_usize));
    for line in text.lines() {
        let sign = line.chars().next().unwrap_or(' ');
        let left = match sign {
            '-' => &mut old,
            '+' => &mut new,
            _ => &mut (0, 0),
        };
        if left.1 > 0 {
            let number = left.0;
            *left = (left.0.saturating_add(1), left.1.saturating_sub(1));
            out.line(number, sign, line.get(1..).unwrap_or_default());
        } else if let Some(rest) = line.strip_prefix("@@ ") {
            if !head.is_empty() {
                out.file(&named(&head));
                head.clear();
            }
            let mut sides = rest.split(' ').filter_map(range);
            old = sides.next().unwrap_or_default();
            new = sides.next().unwrap_or_default();
        } else if !line.starts_with('\\') {
            if line.starts_with("diff --git ") && !head.is_empty() {
                out.file(&named(&head));
                head.clear();
            }
            head.push(line);
        }
    }
    if !head.is_empty() {
        out.file(&named(&head));
    }
    out
}

/// An untracked file: its text when it is a small regular file.
fn untracked(top: &Path, name: &str, out: &mut Rows) {
    let at = top.join(name);
    let small =
        std::fs::symlink_metadata(&at).is_ok_and(|meta| meta.is_file() && meta.len() < SHOWN);
    let text = small.then(|| std::fs::read(&at).ok()).flatten();
    let text = text.and_then(|bytes| String::from_utf8(bytes).ok());
    let Some(text) = text.filter(|text| !text.contains('\0')) else {
        out.rows
            .extend([String::new(), format!("{name} · untracked, not shown")]);
        return;
    };
    let count = text.lines().count();
    let lines = if count == 1 { "line" } else { "lines" };
    out.rows.extend([
        String::new(),
        format!("{name} · untracked · {count} {lines}"),
    ]);
    let before = out.added;
    for (at, line) in (1..).zip(text.lines()) {
        out.line(at, '+', line);
    }
    // Counted apart: Git does not count what it does not track.
    out.added = before;
}

/// Settings that turn off every filter program the configuration names:
/// `.gitattributes` in the work tree selects among them, and a diff runs
/// `clean`. A filtered file is then compared as it is on disk.
fn unfiltered(top: &Path) -> Vec<String> {
    let names = ["config", "--name-only", "-z", "--get-regexp", "^filter\\."];
    // Git exits 1 when no filter is configured.
    let found = git(top, &names).unwrap_or_default();
    let mut out = Vec::new();
    for key in found.split('\0').filter(|key| !key.is_empty()) {
        let off = if key.ends_with(".required") {
            "false"
        } else {
            ""
        };
        out.extend(["-c".to_owned(), format!("{key}={off}")]);
    }
    out
}

/// The work tree at `cwd` against `HEAD`; or why there is nothing to page,
/// in one line.
pub fn diff(cwd: &Path) -> Result<Sheet, String> {
    let top = crate::start::top_level(cwd).ok_or("no Git repository here")?;
    let head = git(&top, &["rev-parse", "--short", "--verify", "HEAD"])?;
    let head = head.trim();
    let off = unfiltered(&top);
    let mut args: Vec<&str> = off.iter().map(String::as_str).collect();
    args.extend(DIFF);
    let text = git(&top, &args)?;
    let others = git(&top, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    let others: Vec<&str> = others.split('\0').filter(|name| !name.is_empty()).collect();
    let mut found = parse(&text);
    if found.files == 0 && others.is_empty() {
        return Err(format!("the work tree matches HEAD {head}"));
    }
    for name in &others {
        if found.rows.len() > ROWS {
            break;
        }
        untracked(&top, name, &mut found);
    }
    let files = if found.files == 1 { "file" } else { "files" };
    let title = format!(
        "HEAD {head} against the work tree · {} {files} · +{} −{} · {} untracked",
        found.files,
        found.added,
        found.removed,
        others.len()
    );
    let more = found.rows.len().saturating_sub(ROWS);
    if more > 0 {
        found.rows.truncate(ROWS);
        found
            .rows
            .push(format!("… {more} or more rows not shown: git diff HEAD"));
    }
    Ok(Sheet {
        name: "diff",
        title,
        rows: found.rows,
    })
}

/// One Core verb that reads, for the operator: its rows, with its exit code
/// when it is not 0.
pub fn kb(tool: &crate::tools::Kb, line: &str) -> Result<Sheet, String> {
    let page = |title: &str, rows| Sheet {
        name: "kb",
        title: title.to_owned(),
        rows,
    };
    if line.is_empty() {
        return Ok(page("the verbs that read · /kb VERB …", verbs(tool)));
    }
    let (text, exit) = tool.look(line)?;
    let mut rows: Vec<String> = text.trim_end().lines().map(str::to_owned).collect();
    if exit != 0 {
        rows.push(format!("exit {exit}"));
    }
    Ok(page(line, rows))
}

/// Whether a verb only reads. Judged on the verb Core parsed, not on the
/// words typed, and by name: a verb that is not here is refused.
pub fn reads(verb: &Verb) -> bool {
    match verb {
        Verb::At { verb, .. } | Verb::Narrowed { verb, .. } => reads(verb),
        Verb::Gate(gate) => matches!(gate, GateVerb::Status { .. } | GateVerb::Lines { .. }),
        Verb::Plan(plan) => matches!(plan, PlanVerb::Status { .. } | PlanVerb::Compare(_)),
        Verb::Delta(delta) => match delta {
            DeltaVerb::Narrowed(delta, _) => !matches!(**delta, DeltaVerb::Mark(_)),
            delta => !matches!(delta, DeltaVerb::Mark(_)),
        },
        verb => matches!(
            verb,
            Verb::Brief { .. }
                | Verb::Context { .. }
                | Verb::Path { .. }
                | Verb::Why { .. }
                | Verb::Stale { .. }
                | Verb::Find { .. }
                | Verb::FindWhere { .. }
                | Verb::FindEach { .. }
                | Verb::FindEval { .. }
                | Verb::RunsIdle { .. }
                | Verb::Runs { .. }
                | Verb::Status { .. }
                | Verb::Impact { .. }
                | Verb::Uses { .. }
                | Verb::Timeline { .. }
                | Verb::Resume { .. }
                | Verb::Packet { .. }
                | Verb::Lint { .. }
                | Verb::Check { .. }
        ),
    }
}

/// Core's own help for the verbs `/kb` runs.
fn verbs(tool: &crate::tools::Kb) -> Vec<String> {
    let help = writfold_app::kb::main(&["help".to_owned()], tool.cwd.clone()).stdout;
    let mut shown = false;
    let mut rows = Vec::new();
    for line in help.lines() {
        let entry = line
            .strip_prefix("  ")
            .filter(|rest| !rest.starts_with(' '));
        if let Some(entry) = entry {
            let verb = entry.split(' ').next().unwrap_or_default();
            shown = crate::tools::kb::KB_VERBS.contains(&verb)
                && !entry.contains("--here")
                && !crate::core_policy::kb_changes(entry);
        }
        if shown && line.starts_with("  ") {
            rows.push(line.to_owned());
        }
    }
    rows
}

#[cfg(test)]
mod tests;

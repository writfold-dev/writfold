//! `writfold kb export [--run ID] [--project P] [--repo DIR] [--kb DIR]`:
//! one JSON document (`writfold-export/2`) bundling the `--json` answers
//! of the eight verbs a person reads to see a run (#489). Each part is the
//! verb run exactly as `writfold kb <verb> --json` runs it, its stdout kept
//! byte for byte beside its exit code; a refused part stays in its place
//! with its refusal. The process exit is the worst part's, in the order
//! `kb check` uses ([`writfold_kb::check::severity`]). No rule is added:
//! the document composes answers that are already judged. Tested, not
//! proved.
use super::Outcome;
use std::path::{Path, PathBuf};

pub const HELP: &str = "usage: writfold kb export [--run ID] [--project P] [--repo DIR] [--kb DIR]
One JSON document, schema writfold-export/2: the --json answers of
runs --plan, plan status --gates, gate status, timeline, resume,
guard status, stale --cached and brief, each with its command and exit
code. A refused part keeps its place with its refusal. Read-only. The
run is --run, else the current run, else the first listed run. Exit: the
worst part's (1, then 3, then 2, then 0).
";

const SCHEMA: &str = "writfold-export/2";

#[derive(Default)]
struct Args {
    run: Option<String>,
    project: Option<String>,
    repo: Option<String>,
    kb: Option<String>,
}

fn parse(words: &[String]) -> Result<Args, String> {
    let mut args = Args::default();
    let mut rest = words.iter();
    while let Some(flag) = rest.next() {
        let slot = match flag.as_str() {
            "--run" => &mut args.run,
            "--project" => &mut args.project,
            "--repo" => &mut args.repo,
            "--kb" => &mut args.kb,
            other => return Err(format!("unknown flag {other}")),
        };
        match rest.next() {
            Some(value) if !value.is_empty() => *slot = Some(value.clone()),
            _ => return Err(format!("{flag} needs a value")),
        }
    }
    Ok(args)
}

/// One part: its name, the verb's words, and what the verb printed.
struct Part {
    name: &'static str,
    verb: Vec<String>,
    stdout: String,
    stderr: String,
    exit: u8,
}

fn words(list: &[&str]) -> Vec<String> {
    list.iter().map(|w| (*w).to_owned()).collect()
}

/// Run `writfold kb <verb> --json [--kb DIR]` as the binary would.
fn part(name: &'static str, verb: Vec<String>, args: &Args, cwd: &Path) -> Part {
    let mut line = verb.clone();
    line.push("--json".to_owned());
    if let Some(kb) = &args.kb {
        line.extend(["--kb".to_owned(), kb.clone()]);
    }
    let out = super::main(&line, cwd.to_path_buf());
    Part {
        name,
        verb,
        stdout: out.stdout,
        stderr: out.stderr,
        exit: out.code,
    }
}

/// The run the parts are about: `--run`, else the seat's current run,
/// else the first run the `runs` answer lists.
fn chosen_run(args: &Args, cwd: &Path, runs: &Part) -> Option<String> {
    if let Some(run) = &args.run {
        return Some(run.clone());
    }
    let kb = args.kb.as_ref().map(PathBuf::from);
    let mut ws = writfold_kb::workspace::discover(kb.as_deref(), cwd).ok();
    let session = writfold_kb::seat::session_from_env();
    if let Some(ws) = ws.as_mut() {
        // The seat the verbs read: this session's pointer first.
        ws.seat.session = writfold_kb::seat::session_id(session.as_deref());
    }
    if let Some(current) = ws.as_ref().and_then(writfold_kb::runs::current_in) {
        return Some(current);
    }
    let listed: Listed = serde_json::from_str(&runs.stdout).ok()?;
    let first = listed.rows.into_iter().find(|row| row.kind == "run")?;
    Some(first.id)
}

/// The part of the `runs` answer the selection reads.
#[derive(serde::Deserialize)]
struct Listed {
    rows: Vec<Listing>,
}

#[derive(serde::Deserialize)]
struct Listing {
    kind: String,
    id: String,
}

fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "null".to_owned())
}

/// A part as JSON: the answer's own bytes when it printed JSON, else
/// `null` and its refusal.
fn render(part: &Part) -> String {
    let answer = part.stdout.trim_end();
    let is_json = serde_json::from_str::<serde::de::IgnoredAny>(answer).is_ok();
    let verb: Vec<String> = part.verb.iter().map(|w| quoted(w)).collect();
    let (answer, refusal) = if is_json && !answer.is_empty() {
        (answer.to_owned(), "null".to_owned())
    } else {
        let why = [part.stdout.trim(), part.stderr.trim()]
            .iter()
            .filter(|t| !t.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join("\n");
        ("null".to_owned(), quoted(&why))
    };
    format!(
        "{{\"name\":{},\"verb\":[{}],\"exit\":{},\"answer\":{answer},\"refusal\":{refusal}}}",
        quoted(part.name),
        verb.join(","),
        part.exit
    )
}

fn run_parts(args: &Args, cwd: &Path, run: Option<&str>, runs: Part) -> Vec<Part> {
    let mut parts = vec![runs];
    let with_repo = |mut verb: Vec<String>| {
        if let Some(repo) = &args.repo {
            verb.extend(["--repo".to_owned(), repo.clone()]);
        }
        verb
    };
    let per_run: [(&'static str, Vec<String>); 4] = match run {
        Some(r) => [
            (
                "plan",
                with_repo(words(&["plan", "status", "--gates", "--run", r])),
            ),
            ("gates", with_repo(words(&["gate", "status", "--run", r]))),
            ("timeline", words(&["timeline", r])),
            ("resume", words(&["resume", r])),
        ],
        None => [
            ("plan", with_repo(words(&["plan", "status", "--gates"]))),
            ("gates", with_repo(words(&["gate", "status"]))),
            ("timeline", words(&["timeline"])),
            ("resume", words(&["resume"])),
        ],
    };
    for (name, verb) in per_run {
        parts.push(part(name, verb, args, cwd));
    }
    parts.push(part("guards", words(&["guard", "status"]), args, cwd));
    let project: Vec<String> = args.project.iter().cloned().collect();
    let stale = [
        vec!["stale".to_owned()],
        project.clone(),
        words(&["--cached"]),
    ]
    .concat();
    parts.push(part("stale", stale, args, cwd));
    parts.push(part(
        "brief",
        [vec!["brief".to_owned()], project].concat(),
        args,
        cwd,
    ));
    parts
}

pub fn main(words_in: &[String], cwd: PathBuf) -> Outcome {
    if words_in.iter().any(|w| w == "--help" || w == "-h") {
        return Outcome {
            stdout: HELP.to_owned(),
            stderr: String::new(),
            code: 0,
        };
    }
    let args = match parse(words_in) {
        Ok(args) => args,
        Err(message) => {
            return Outcome {
                stdout: String::new(),
                stderr: format!("writfold kb export: {message}\n{HELP}"),
                code: 1,
            };
        }
    };
    let runs = part("runs", words(&["runs", "--plan"]), &args, &cwd);
    let run = chosen_run(&args, &cwd, &runs);
    let parts = run_parts(&args, &cwd, run.as_deref(), runs);
    let worst = (parts.iter().map(|p| p.exit))
        .max_by_key(|code| writfold_kb::check::severity(*code))
        .unwrap_or(0);
    let selected = |value: Option<&str>| value.map_or_else(|| "null".to_owned(), quoted);
    let rendered: Vec<String> = parts.iter().map(render).collect();
    let stdout = format!(
        "{{\"schema\":{},\"selected\":{{\"run\":{},\"project\":{}}},\"parts\":[{}]}}\n",
        quoted(SCHEMA),
        selected(run.as_deref()),
        selected(args.project.as_deref()),
        rendered.join(",")
    );
    Outcome {
        stdout,
        stderr: String::new(),
        code: worst,
    }
}

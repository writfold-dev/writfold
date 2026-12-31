//! What each verb writes (#230): every form `kb help` lists has a row in
//! `writfold_app::kb::effects` (`EFFECT_COVERAGE … remainder=0`); each row
//! classed `never` that names an example is run on a fixture clone, and
//! `HEAD` and `git status --porcelain --untracked-files=all` are the same
//! after it; the guide's table equals the source's
//! (`WRITFOLD_KB_BLESS=1` rewrites it).
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

type TestResult<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// A fixture KB clone and a directory to run in.
struct World {
    base: PathBuf,
    kb: PathBuf,
    code: PathBuf,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.base);
    }
}

fn git(dir: &Path, args: &[&str]) -> TestResult<String> {
    let out = Command::new("git")
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(format!("git {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn copy(from: &Path, to: &Path) -> TestResult {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// The basic fixture KB, committed, beside an empty code directory. Its
/// placeholders are left as written: no verb here needs them resolved.
fn world() -> TestResult<World> {
    let base = std::env::temp_dir().join(format!(
        "writfold-effects-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&base);
    let (kb, code) = (base.join("kb"), base.join("code"));
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kb/basic");
    copy(&fixture, &kb)?;
    std::fs::create_dir_all(&code)?;
    git(&kb, &["init", "-q"])?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "fixture KB"])?;
    Ok(World { base, kb, code })
}
use writfold_app::kb::effects::{Effect, rows, table};
use writfold_app::kb::{USAGE, cli, main};

/// The verbs whose second word names a form of its own.
const GROUPS: [&str; 18] = [
    "report",
    "reports",
    "index",
    "agent",
    "guard",
    "record",
    "cite",
    "snapshots",
    "checker",
    "propose",
    "proposals",
    "gate",
    "deliver",
    "handoff",
    "catalog",
    "plan",
    "hook",
    "delta",
];

/// Each form `kb help` lists: a verb, or a group verb and its second word
/// (alternatives split at `|`, and `| verb word` later on the line).
fn forms() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in USAGE.lines() {
        let Some(text) = line.strip_prefix("  ").filter(|l| !l.starts_with(' ')) else {
            continue;
        };
        for part in text.split(" | ") {
            let mut words = part.split_whitespace();
            let (Some(verb), second) = (words.next(), words.next()) else {
                continue;
            };
            let verb = verb.split('|').next().unwrap_or(verb);
            // A part that does not start with a verb is an alternative's
            // arguments (`| --since REV`, `| EVENT`).
            if !(cli::VERBS.contains(&verb) || verb == "hook") {
                continue;
            }
            let second = second.map(|w| w.trim_start_matches('[').trim_end_matches(']'));
            let word = second.filter(|w| {
                GROUPS.contains(&verb)
                    && w.chars()
                        .all(|c| c.is_ascii_lowercase() || c == '-' || c == '|')
            });
            let named: Vec<String> = match word {
                Some(w) if verb != "propose" => {
                    w.split('|').map(|w| format!("{verb} {w}")).collect()
                }
                Some(w) if verb == "delta" => vec![format!("{verb} {w}")],
                _ => vec![verb.to_owned()],
            };
            for form in named {
                if !out.contains(&form) {
                    out.push(form);
                }
            }
        }
    }
    out
}

/// A row covers a form when its own form is the form or starts with it
/// and a flag (`find --each` covers nothing but itself; `find` covers
/// `find`).
fn covers(e: &Effect<'_>, form: &str) -> bool {
    e.form == form
        || e.form
            .strip_prefix(form)
            .is_some_and(|r| r.starts_with(" --"))
}

#[test]
fn every_form_kb_help_lists_has_a_row() -> TestResult {
    let rows = rows().ok_or("a row of EFFECTS does not have five columns")?;
    let forms = forms();
    let left: Vec<&String> = (forms.iter())
        .filter(|f| !rows.iter().any(|e| covers(e, f)))
        .collect();
    let judged = rows.iter().filter(|e| e.example.is_some()).count();
    let out = rows.iter().filter(|e| e.out.is_some()).count();
    println!(
        "EFFECT_COVERAGE judged={judged} declared_out={out} remainder={} of {}",
        left.len(),
        rows.len() + left.len()
    );
    assert!(left.is_empty(), "forms kb help lists with no row: {left:?}");
    for e in &rows {
        assert!(
            e.example.is_some() || e.out.is_some_and(|w| w.len() > 10),
            "{}: neither an example nor a reason",
            e.form
        );
        assert!(
            e.tracked != "never" || e.example.is_some() || e.form == "gate verify",
            "{}: a read form the conformance test does not run",
            e.form
        );
    }
    let deliver = rows.iter().find(|e| e.form == "deliver check");
    assert_eq!(deliver.map(|e| e.tracked), Some("always"));
    Ok(())
}

/// `HEAD` and every tracked or untracked path's status.
fn state(kb: &Path) -> TestResult<String> {
    let head = git(kb, &["rev-parse", "HEAD"])?;
    let status = git(kb, &["status", "--porcelain", "--untracked-files=all"])?;
    Ok(format!("{head}\n{status}"))
}

/// Run `writfold kb <example> --kb <fixture>`; refuse an example the
/// parser does not take, so a row cannot pass by never running.
fn run(w: &World, example: &str) -> TestResult {
    let mut args: Vec<String> = example.split_whitespace().map(str::to_owned).collect();
    args.extend(["--kb".to_owned(), w.kb.display().to_string()]);
    let out = main(&args, w.code.clone());
    let parsed = !out.stderr.contains("unexpected argument") && !out.stderr.contains("Usage:");
    if !parsed {
        return Err(format!("writfold kb {example}: not parsed: {}", out.stderr).into());
    }
    Ok(())
}

#[test]
fn a_read_form_leaves_head_and_the_work_tree_unchanged() -> TestResult {
    let w = world()?;
    let before = state(&w.kb)?;
    for e in rows().unwrap_or_default() {
        let (Some(example), "never") = (e.example, e.tracked) else {
            continue;
        };
        if e.form.starts_with("hook ") {
            // A hook reads its event from stdin: judged below.
            continue;
        }
        run(&w, example)?;
        let after = state(&w.kb)?;
        assert_eq!(before, after, "writfold kb {example} wrote a tracked file");
    }
    Ok(())
}

#[test]
fn the_hooks_leave_head_and_the_work_tree_unchanged() -> TestResult {
    use writfold_kb::hook::{HookEnv, run};
    let w = world()?;
    let before = state(&w.kb)?;
    let env = HookEnv {
        home: None,
        kb: Some(w.kb.clone()),
        cwd: w.code.clone(),
        now: Some(1_762_819_200),
    };
    let cwd = w.code.display().to_string();
    for (event, name) in [
        ("session-start", "SessionStart"),
        ("pre-compact", "PreCompact"),
        ("post-compact", "PostCompact"),
        ("pre-tool-use", "PreToolUse"),
        ("post-tool-use", "PostToolUse"),
        ("stop", "Stop"),
        ("session-end", "SessionEnd"),
        ("interrupt", "Interrupt"),
    ] {
        let input = format!(
            "{{\"session_id\":\"effects\",\"cwd\":{cwd:?},\"hook_event_name\":\"{name}\",\"tool_name\":\"Bash\",\"tool_input\":{{\"command\":\"ls\"}}}}"
        );
        run(event, &input, &env);
        assert_eq!(before, state(&w.kb)?, "hook {event} wrote a tracked file");
    }
    Ok(())
}

#[test]
fn the_guide_table_is_the_source_table() -> TestResult {
    let guide = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/guide/kb-layout.md");
    let text = std::fs::read_to_string(&guide)?;
    let (begin, end) = ("<!-- effects:begin -->\n", "<!-- effects:end -->");
    let start = text.find(begin).ok_or("no effects:begin marker")? + begin.len();
    let stop = text.find(end).ok_or("no effects:end marker")?;
    let want = table();
    if text.get(start..stop) != Some(want.as_str()) {
        if std::env::var_os("WRITFOLD_KB_BLESS").is_some() {
            let fixed = format!("{}{want}{}", &text[..start], &text[stop..]);
            std::fs::write(&guide, fixed)?;
            return Ok(());
        }
        return Err(
            "docs/guide/kb-layout.md's effects table differs; WRITFOLD_KB_BLESS=1 rewrites it"
                .into(),
        );
    }
    Ok(())
}

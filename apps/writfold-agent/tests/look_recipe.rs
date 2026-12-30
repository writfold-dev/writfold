//! #1578: Rehearsal of the law behind `docs/guide/recipes/look-at-a-page.md`.
//!
//! 1. Always runs (even without bubblewrap): a KB rule requiring
//!    `saw:file.read:<rendered-png>` stays unmet after a look (`Cover::Unknown`),
//!    returning the exact #1591 refusal, while a mechanical check gate beside it
//!    passes and records a receipt that satisfies a blocking stop rule.
//! 2. When bubblewrap is available: contained commands lose writes to `/tmp` and
//!    `$HOME` on exit, persist writes under `.gitignore`d `.tmp/looks/`, isolate
//!    `127.0.0.1` across separate `network: false` sandboxes, and allow one-command
//!    loopback and contained `kb gate run`.
use std::path::{Path, PathBuf};
use writfold_runtime::contain::{Folders, Spec, Tools, available};
use writfold_runtime::testdir::{Dir, command};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Valid 16x16 RGB PNG (82 bytes, within 1 MiB, 4,096 px/side, 8,847,360 px).
const PNG_16X16: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 16, 0, 0, 0, 16, 8, 2,
    0, 0, 0, 144, 145, 104, 54, 0, 0, 0, 25, 73, 68, 65, 84, 120, 156, 99, 20, 147, 144, 101, 32,
    5, 48, 145, 164, 122, 84, 195, 168, 134, 33, 165, 1, 0, 25, 50, 0, 107, 82, 2, 96, 146, 0, 0,
    0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

const LOOK_RULE: &str = "\
schema = \"writfold-guard-rule/1\"
id = \"look-first\"
event = \"pre-tool-use\"
tools = [\"edit\"]
paths = [\"ui/**\"]
require = [\"saw:file.read:.tmp/looks/*.png\"]
action = \"deny\"
";

const STOP_RULE: &str = "\
schema = \"writfold-guard-rule/1\"
id = \"render-gate\"
event = \"stop\"
require = [\"gate:render-check\"]
action = \"block\"
limit = 2
description = \"the turn does not end before render-check passes\"
";

const CHECK_SCRIPT: &str = "\
#!/bin/sh
set -eu
png=\"${1:-.tmp/looks/page.png}\"
test -f \"$png\"
sz=$(wc -c < \"$png\")
test \"$sz\" -ge 24 && test \"$sz\" -le 1048576
sig=$(od -An -tx1 -N8 \"$png\" | tr -d ' \\n')
test \"$sig\" = \"89504e470d0a1a0a\"
set -- $(od -An -tu1 -j16 -N8 \"$png\")
w=$(( ($1 << 24) | ($2 << 16) | ($3 << 8) | $4 ))
h=$(( ($5 << 24) | ($6 << 16) | ($7 << 8) | $8 ))
test \"$w\" -ge 1 && test \"$w\" -le 4096
test \"$h\" -ge 1 && test \"$h\" -le 4096
test $(( w * h )) -le 8847360
";

const ONE_CMD_LOOPBACK: &str = r#"
python3 -m http.server 18741 --bind 127.0.0.1 --directory ui >/dev/null 2>&1 &
s=$!
python3 - <<'PY'
import time, urllib.request
for _ in range(40):
    try:
        r = urllib.request.urlopen('http://127.0.0.1:18741/page.html', timeout=1)
        assert r.status == 200 and b'Writfold' in r.read()
        break
    except Exception:
        time.sleep(0.05)
else:
    raise SystemExit(1)
PY
rc=$?
kill "$s" 2>/dev/null || true
wait "$s" 2>/dev/null || true
exit "$rc"
"#;

fn gate_toml(contained: bool) -> String {
    let outputs = if contained { "outputs = []\n" } else { "" };
    format!(
        "schema = \"writfold-gate/1\"\nid = \"render-check\"\nversion = 1\n\
         class = \"mechanical\"\nargv = [\"sh\", \"ci/check-look.sh\", \".tmp/looks/page.png\"]\n\
         timeout_seconds = 60\nscope = [\"ui/**\", \"ci/check-look.sh\"]\n{outputs}\
         description = \"rendered PNG exists and fits Writfold picture limits\"\n"
    )
}

fn put(path: &Path, bytes: &[u8]) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, bytes)?;
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> TestResult<String> {
    let out = command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
        .args(args)
        .output()?;
    if !out.status.success() {
        return Err(format!("git {args:?}: {}", String::from_utf8_lossy(&out.stderr)).into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn kb_world(name: &str) -> TestResult<(Dir, PathBuf, String)> {
    let dir = Dir::new(&format!("look-recipe-{name}"))?;
    std::fs::create_dir_all(dir.join("tmp"))?;
    let kb = dir.join("kb");
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    put(&kb.join(".gitignore"), b".tmp/\n")?;
    put(&kb.join("ui/page.html"), b"<h1>Writfold</h1>\n")?;
    put(&kb.join("ci/check-look.sh"), CHECK_SCRIPT.as_bytes())?;
    git(&kb, &["init", "-q"])?;
    git(&kb, &["add", ".gitignore", "ui", "ci"])?;
    git(&kb, &["commit", "-q", "-m", "seed look recipe"])?;
    let kb = std::fs::canonicalize(&kb)?;
    let args: Vec<String> = [
        "checkpoint",
        "--new-run",
        "--project",
        "demo",
        "--task",
        "look-recipe",
        "--note",
        "start",
    ]
    .iter()
    .map(|a| (*a).to_owned())
    .collect();
    let out = writfold_app::kb::main(&args, kb.clone());
    let run = out
        .stdout
        .split_whitespace()
        .nth(1)
        .filter(|id| id.starts_with("run-"))
        .ok_or(format!("no run: {}{}", out.stdout, out.stderr))?
        .to_owned();
    Ok((dir, kb, run))
}

fn run_script(kb: &Path, run: &str, session: &str, script: &str) -> TestResult<(String, i32)> {
    let path = kb.with_file_name(format!("{session}.script.json"));
    put(&path, script.as_bytes())?;
    let out = command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("TMPDIR", kb.with_file_name("tmp"))
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(["--run", run, "--session", session, "--script"])
        .arg(&path)
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    Ok((text, out.status.code().unwrap_or(-1)))
}

fn sandbox_cmd(kb: &Path, write: bool, argv: &[String]) -> std::process::Command {
    let more = Folders::default();
    let tools = Tools::default();
    writfold_runtime::git::host::sandboxed(&Spec {
        tree: kb,
        kb,
        write,
        network: false,
        more: &more,
        outputs: &[],
        tools: &tools,
        cwd: kb,
        env: &[],
        argv,
    })
}

#[test]
fn look_stays_unmet_while_mechanical_gate_passes() -> TestResult {
    let (_dir, kb, run) = kb_world("law")?;
    put(&kb.join(".tmp/looks/page.png"), PNG_16X16)?;
    assert!(!git(&kb, &["status", "--short"])?.contains(".tmp"));
    put(
        &kb.join(".writfold/guards/look-first.toml"),
        LOOK_RULE.as_bytes(),
    )?;

    let look_script = r#"{"prompt": "Look at the page and update ui/page.html.", "turns": [
  [{"call": {"tool": "read", "kind": "read", "subject": ".tmp/looks/page.png"}}],
  [{"call": {"tool": "edit", "kind": "write", "subject": "ui/page.html", "args": "{\"old\": \"Writfold\", \"new\": \"Updated\"}"}}],
  [{"text": "Edit stayed refused."}, "done"]
 ]}"#;
    let (text, code) = run_script(&kb, &run, "s-look-law", look_script)?;
    assert_eq!(code, 0, "{text}");
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let exact = "saw:file.read:.tmp/looks/*.png is not met: .tmp/looks/page.png was looked at, \
                 and a look is not a read. Nothing the agent can do meets this for a picture: \
                 narrow the rule's glob, or set the rule to mode = \"audit\".";
    assert!(flat.contains(exact), "missing #1591 wording:\n{text}");
    let ledger = std::fs::read_to_string(kb.join(".git/writfold/sessions/s-look-law.jsonl"))?;
    assert!(ledger.contains("\"kind\":\"tool\"") && ledger.contains("\".tmp/looks/page.png\""));
    assert!(!ledger.contains("\"kind\":\"file.read\""), "{ledger}");

    std::fs::remove_file(kb.join(".writfold/guards/look-first.toml"))?;
    put(
        &kb.join(".writfold/gates/render-check.toml"),
        gate_toml(false).as_bytes(),
    )?;
    put(
        &kb.join(".writfold/guards/render-gate.toml"),
        STOP_RULE.as_bytes(),
    )?;

    let stop_only = r#"{"prompt": "Finish.", "turns": [
  [{"text": "Done."}, "done"], [{"text": "Done."}, "done"], [{"text": "Done."}, "done"]
 ]}"#;
    let (before, code_before) = run_script(&kb, &run, "s-before-gate", stop_only)?;
    assert_eq!(code_before, 3, "{before}");
    assert!(before.contains("✗ refused at stop") && before.contains("gate run render-check"));

    let gate_args: Vec<String> = ["gate", "run", "render-check", "--run", &run]
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    let gate_out = writfold_app::kb::main(&gate_args, kb.clone());
    assert_eq!(gate_out.code, 0, "{}{}", gate_out.stdout, gate_out.stderr);
    assert!(
        gate_out.stdout.contains("[satisfied]"),
        "{}",
        gate_out.stdout
    );

    let settle = r#"{"prompt": "Finish.", "turns": [[{"text": "Gate passed."}, "done"]]}"#;
    let (after, code_after) = run_script(&kb, &run, "s-after-gate", settle)?;
    assert_eq!(code_after, 0, "{after}");
    assert!(after.contains("status: done"), "{after}");
    Ok(())
}

#[test]
fn contained_render_persists_in_ignored_folder_and_isolates_loopback() -> TestResult {
    if !available() {
        eprintln!("containment is unavailable here; skipping bubblewrap rehearsal");
        return Ok(());
    }
    let (_dir, kb, run) = kb_world("contained")?;
    let sh = |write: bool, script: &str| -> TestResult<std::process::Output> {
        let argv = vec!["/bin/sh".to_owned(), "-c".to_owned(), script.to_owned()];
        Ok(sandbox_cmd(&kb, write, &argv).output()?)
    };

    // Measurement 1: `/tmp` and `$HOME` vanish on exit; `.tmp/looks/` persists untracked.
    let w1 = "mkdir -p .tmp/looks && printf x > /tmp/v && printf x > \"$HOME/v2\" && cp ci/check-look.sh .tmp/looks/m";
    assert!(sh(true, w1)?.status.success());
    assert!(
        sh(
            false,
            "test ! -e /tmp/v && test ! -e \"$HOME/v2\" && test -f .tmp/looks/m"
        )?
        .status
        .success()
    );
    assert!(!git(&kb, &["status", "--short"])?.contains(".tmp"));
    assert!(!sh(false, "printf x > .tmp/looks/ro")?.status.success());

    // Measurement 2: separate `network: false` sandboxes isolate loopback; one command shares it.
    let srv = [
        "/usr/bin/python3",
        "-m",
        "http.server",
        "18742",
        "--bind",
        "127.0.0.1",
        "--directory",
        "ui",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect::<Vec<_>>();
    let mut bg = sandbox_cmd(&kb, false, &srv).spawn()?;
    std::thread::sleep(std::time::Duration::from_millis(300));
    let iso = sh(
        false,
        "python3 -c \"import urllib.request; urllib.request.urlopen('http://127.0.0.1:18742/', timeout=1)\"",
    )?;
    let _ = bg.kill();
    let _ = bg.wait();
    assert!(
        !iso.status.success(),
        "separate sandbox reached bg loopback"
    );
    let one = sh(false, ONE_CMD_LOOPBACK)?;
    assert!(
        one.status.success(),
        "{}",
        String::from_utf8_lossy(&one.stderr)
    );

    // Contained mechanical gate via `writfold-agent --script` (`outputs = []`).
    put(&kb.join(".tmp/looks/page.png"), PNG_16X16)?;
    put(
        &kb.join(".writfold/gates/render-check.toml"),
        gate_toml(true).as_bytes(),
    )?;
    put(
        &kb.join(".writfold/guards/render-gate.toml"),
        STOP_RULE.as_bytes(),
    )?;
    let script = r#"{"prompt": "Check PNG.", "turns": [
  [{"call": {"tool": "kb", "kind": "kb", "subject": "gate run render-check"}}],
  [{"text": "Contained gate passed."}, "done"]
 ]}"#;
    let (text, code) = run_script(&kb, &run, "s-contained-gate", script)?;
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("status: done"), "{text}");
    Ok(())
}

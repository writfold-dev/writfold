//! `web` through the whole binary: what a refusal says to write, and what
//! is asked about a server of this machine. No real network.
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const PAGE: &str = "<html><body><h1>Limits</h1><p>The limit is 40 per minute.</p></body></html>";
const MODE: &str = "schema = \"writfold-delivery-mode/1\"\nmode = \"notes\"\nchecks = [\"claims.cited-fresh\"]\nmin_citations = 1\n";
const SOURCE: &str =
    "schema = \"writfold-source/1\"\nkind = \"web\"\nfreshness = \"ttl\"\ndefault_ttl = \"1d\"\n";

fn serve() -> TestResult<String> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let origin = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") && stream.read_exact(&mut byte).is_ok() {
                head.push(byte[0]);
            }
            let reply = if String::from_utf8_lossy(&head).contains("/robots.txt") {
                "HTTP/1.1 404 X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned()
            } else {
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{PAGE}",
                    PAGE.len()
                )
            };
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    Ok(origin)
}

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> TestResult {
    let ok = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
        .args(args)
        .status()?
        .success();
    ok.then_some(())
        .ok_or_else(|| format!("git {args:?}").into())
}

fn kb_verb(kb: &Path, words: &[&str]) -> String {
    let args: Vec<String> = words.iter().map(|w| (*w).to_owned()).collect();
    let out = writfold_app::kb::main(&args, kb.to_path_buf());
    out.stdout + &out.stderr
}

/// The scratch directory (kept alive by the caller; the KB and the files
/// beside it live inside it), the KB, and the run.
fn world(name: &str) -> TestResult<(Dir, PathBuf, String)> {
    let dir = Dir::new(&format!("web-e2e-{name}"))?;
    let kb = dir.join("kb");
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    put(&kb.join("README.md"), "demo\n")?;
    put(&kb.join(".writfold/deliveries/notes.toml"), MODE)?;
    put(&kb.join(".writfold/sources/web.toml"), SOURCE)?;
    git(&kb, &["init", "-q"])?;
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "fixture"])?;
    let kb = std::fs::canonicalize(&kb)?;
    let out = kb_verb(
        &kb,
        &[
            "checkpoint",
            "--new-run",
            "--project",
            "demo",
            "--task",
            "web",
            "--note",
            "start",
        ],
    );
    let run = out
        .split_whitespace()
        .nth(1)
        .filter(|id| id.starts_with("run-"))
        .ok_or(format!("no run: {out}"))?
        .to_owned();
    Ok((dir, kb, run))
}

/// The agent over a script, with the home beside the KB as it stands.
fn agent_in(kb: &Path, run: &str, session: &str, script: &str) -> TestResult<String> {
    let home = kb.with_extension("home");
    std::fs::create_dir_all(&home)?;
    let file = kb.with_extension("script.json");
    put(&file, script)?;
    let out = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"))
        .env("HOME", &home)
        .current_dir(kb)
        .arg("--kb")
        .arg(kb)
        .args(["--run", run, "--session", session, "--script"])
        .arg(file)
        .output()?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr))
}

fn journal(kb: &Path, session: &str) -> String {
    std::fs::read_to_string(kb.join(format!(".git/writfold/journal/session-{session}.jsonl")))
        .unwrap_or_default()
}

/// #1339: with no web origin listed, a run with nobody to ask refuses and
/// says what to write. Written as it says, the origin is on the list: the
/// server here is one of this machine, so the fetch is then asked about
/// (#1355), and with nobody to ask it is not made.
#[test]
fn the_next_line_of_a_refusal_can_be_followed_as_written() -> TestResult {
    let origin = serve()?;
    let (_dir, kb, run) = world("next")?;
    let script = format!(
        "{{\"prompt\": \"Look it up.\", \"turns\": [[{{\"call\": {{\"tool\": \"web\", \"kind\": \"web\", \"subject\": \"{origin}/limits\", \"args\": \"\"}}}}], [\"done\"]]}}"
    );
    let home = kb.with_extension("home");
    let text = agent_in(&kb, &run, "s-none", &script)?;
    assert!(!journal(&kb, "s-none").contains("40 per minute"), "{text}");
    let next = format!("write the two lines `[web]` and `allow = [\"{origin}\"]` in");
    assert!(text.contains(&next), "{text}");
    put(
        &home.join(".config/writfold/harness.toml"),
        &format!(
            "schema = \"writfold-harness/1\"\n[web]\nallow = [\"{origin}\"]\n[effects]\nweb = \"held\"\n"
        ),
    )?;
    let text = agent_in(&kb, &run, "s-listed", &script)?;
    assert!(!text.contains(&next), "{text}");
    assert!(text.contains("needs the operator's approval"), "{text}");
    Ok(())
}

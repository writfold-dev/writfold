//! `web` through the whole binary (#677): a page from a server on this
//! machine is fetched at the operator's say, filed as a snapshot, and the
//! citation the result prints passes a delivery's `claims.cited-fresh`; a
//! citation of a page seen too long ago does not. No real network.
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

/// The agent over a script, with the operator's file naming `origin`.
fn agent(kb: &Path, run: &str, session: &str, origin: &str, script: &str) -> TestResult<String> {
    let home = kb.with_extension("home");
    put(
        &home.join(".config/writfold/harness.toml"),
        &format!(
            "schema = \"writfold-harness/1\"\n[effects]\nweb = \"held\"\n[web]\nallow = [\"{origin}\"]\n"
        ),
    )?;
    agent_in(kb, run, session, script)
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
/// says what to write. Written as it says, the page is fetched.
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
    assert!(journal(&kb, "s-listed").contains("40 per minute"), "{text}");
    Ok(())
}

/// The first citation token a result printed.
fn cite_of(journal: &str) -> Option<String> {
    let at = journal.find("\u{27e6}cite kind=web")?;
    let end = journal[at..].find('\u{27e7}')? + at + '\u{27e7}'.len_utf8();
    Some(journal[at..end].to_owned())
}

fn checked(kb: &Path, run: &str, draft: &str) -> String {
    put(&kb.join("draft.md"), draft).ok();
    let said = kb_verb(
        kb,
        &[
            "deliver",
            "prepare",
            "--mode",
            "notes",
            "--from",
            "draft.md",
            "--audience",
            "internal",
            "--destination",
            "#t",
            "--run",
            run,
        ],
    );
    let id = said
        .split_whitespace()
        .find(|w| w.starts_with("20") && w.contains('Z'))
        .unwrap_or("")
        .trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .to_owned();
    kb_verb(kb, &["deliver", "check", &id, "--run", run])
}

#[test]
fn a_fetched_page_is_cited_fresh_and_the_same_page_seen_long_ago_is_not() -> TestResult {
    let origin = serve()?;
    let (_dir, kb, run) = world("cite")?;
    let url = format!("{origin}/limits");
    let script = format!(
        "{{\"prompt\": \"Look it up.\", \"turns\": [[{{\"call\": {{\"tool\": \"web\", \"kind\": \"web\", \"subject\": \"{url}\", \"args\": \"\"}}}}], [\"done\"]]}}"
    );
    let text = agent(&kb, &run, "s-web", &origin, &script)?;
    let journal = journal(&kb, "s-web");
    assert!(
        journal.contains("The limit is 40 per minute."),
        "{text}\n{journal}"
    );
    assert!(
        journal.contains(&format!("\"source\":\"web:{url}\"")),
        "the receipt says web: {journal}"
    );
    let token = cite_of(&journal).ok_or(format!("no citation: {journal}"))?;
    let out = checked(&kb, &run, &format!("The limit is 40 per minute. {token}\n"));
    assert!(
        out.contains("claims.cited-fresh [satisfied]") && out.contains("[ready]"),
        "a page seen now is fresh: {out}"
    );
    // The same page, seen three days ago, is past its one-day lifetime.
    let old = token
        .split("seen=")
        .next()
        .map(|head| format!("{head}seen=2020-01-01T00:00Z\u{27e7}"))
        .ok_or("no token")?;
    let out = checked(&kb, &run, &format!("The limit is 40 per minute. {old}\n"));
    assert!(
        out.contains("claims.cited-fresh [failed]") && !out.contains("[ready]"),
        "a page seen long ago is not: {out}"
    );
    Ok(())
}

/// An attached store `scratch`: an origin, a clone, and its declaration in
/// the KB, committed. Returns the clone.
fn attach(kb: &Path) -> TestResult<PathBuf> {
    let parent = kb.with_extension("stores");
    let origin = parent.join("scratch");
    std::fs::create_dir_all(&origin)?;
    git(&origin, &["init", "-q", "-b", "main"])?;
    put(&origin.join("README.md"), "# Scratch\n")?;
    git(&origin, &["add", "-A"])?;
    git(&origin, &["commit", "-q", "-m", "start"])?;
    git(
        &origin,
        &["config", "receive.denyCurrentBranch", "updateInstead"],
    )?;
    let clone = parent.join("scratch-clone");
    let url = format!("file://{}", origin.display());
    git(kb, &["clone", "-q", &url, &clone.display().to_string()])?;
    put(
        &kb.join(".writfold/stores/scratch.toml"),
        &format!(
            "schema = \"writfold-store/1\"\nname = \"scratch\"\nurl = \"{url}\"\nrole = \"attached\"\npaths = [\"{}\"]\n",
            clone.display()
        ),
    )?;
    git(kb, &["add", "-A"])?;
    git(kb, &["commit", "-q", "-m", "store"])?;
    Ok(std::fs::canonicalize(clone)?)
}

#[test]
fn with_an_attached_store_the_snapshot_is_committed_and_cited_as_a_pair() -> TestResult {
    let origin = serve()?;
    let (_dir, kb, run) = world("pin")?;
    let clone = attach(&kb)?;
    let url = format!("{origin}/limits");
    let script = format!(
        "{{\"prompt\": \"Look it up.\", \"turns\": [[{{\"call\": {{\"tool\": \"web\", \"kind\": \"web\", \"subject\": \"{url}\", \"args\": \"\"}}}}], [\"done\"]]}}"
    );
    let text = agent(&kb, &run, "s-pin", &origin, &script)?;
    let journal = journal(&kb, "s-pin");
    // The host committed the copy but does not push: the store's branch
    // must hold the commit before it can be cited, and the result says so.
    let said = format!("{text}{journal}");
    assert!(said.contains("the copy is committed in scratch"), "{said}");
    let log = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(&clone)
        .args(["log", "--oneline"])
        .output()?;
    assert!(
        String::from_utf8_lossy(&log.stdout).contains("web: "),
        "committed in the store"
    );
    git(&clone, &["push", "-q", "origin", "HEAD"])?;
    let rel = journal
        .split("snapshot: ")
        .nth(1)
        .and_then(|r| r.split("\\n").next())
        .ok_or("no snapshot path")?;
    let pair = kb_verb(&kb, &["cite", "make", "scratch", rel, "1-1"]);
    let code = pair
        .split('\u{27e6}')
        .find(|t| t.starts_with("cite kind=code"))
        .map(|t| {
            format!(
                "\u{27e6}{}\u{27e7}",
                t.split('\u{27e7}').next().unwrap_or("")
            )
        })
        .ok_or(format!("no code token: {pair}"))?;
    let token = cite_of(&journal).ok_or("no web token")?;
    let draft = format!("The limit is 40 per minute. {token} {code}\n");
    let out = checked(&kb, &run, &draft);
    assert!(
        out.contains("claims.cited-fresh [satisfied]") && out.contains("[ready]"),
        "{out}"
    );
    assert!(out.contains("2 citation tokens"), "{out}");
    Ok(())
}

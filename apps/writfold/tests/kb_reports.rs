//! `kb report draft` and `kb reports` (#888), through the binary. `gh` and
//! `curl` on the path are stubs that leave a mark: no verb here runs either,
//! and no test can reach a tracker. That the binary links no network code is
//! the dependency graph's rule (#412).
mod own_home;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

type TestResult<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// The basic fixture KB, a code repository with private names, and a home.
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

fn git(dir: &Path, args: &[&str]) -> TestResult {
    let out = own_home::command("git")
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
    Ok(())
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

fn world() -> TestResult<World> {
    let base = std::env::temp_dir().join(format!(
        "writfold-reports-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    let _ = std::fs::remove_dir_all(&base);
    let (kb, code) = (base.join("kb"), base.join("zebra-payments"));
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/kb/basic");
    copy(&fixture, &kb)?;
    std::fs::create_dir_all(&code)?;
    std::fs::create_dir_all(base.join("bin"))?;
    for stub in ["gh", "curl"] {
        let path = base.join("bin").join(stub);
        let mark = base.join("sent");
        std::fs::write(&path, format!("#!/bin/sh\ntouch '{}'\n", mark.display()))?;
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))?;
    }
    for dir in [&kb, &code] {
        git(dir, &["init", "-q"])?;
    }
    git(&kb, &["add", "-A"])?;
    git(&kb, &["commit", "-q", "-m", "fixture KB"])?;
    git(&code, &["commit", "-q", "--allow-empty", "-m", "c"])?;
    git(&code, &["branch", "rotate-vault-keys"])?;
    git(&code, &["config", "user.name", "Ada Vexley"])?;
    git(&code, &["config", "user.email", "ada@vexley.test"])?;
    let url = "git@git.vexley.test:pay/ledger-core.git";
    git(&code, &["remote", "add", "vexley-upstream", url])?;
    std::fs::create_dir_all(base.join(".config/writfold"))?;
    let sign_in = r#"{"openai": {"refresh_token": "anotherplainword"}}"#;
    std::fs::write(base.join(".config/writfold/auth.json"), sign_in)?;
    // An identity reached only through includes, one of them conditional.
    std::fs::write(
        base.join(".gitconfig"),
        "[includeIf \"gitdir:~/nowhere/\"]\n\tpath = ~/work.gitconfig\n",
    )?;
    std::fs::write(
        base.join("work.gitconfig"),
        "[include]\n\tpath = team.gitconfig\n",
    )?;
    std::fs::write(
        base.join("team.gitconfig"),
        "[user]\n\tname = Quentin Moss\n",
    )?;
    Ok(World { base, kb, code })
}

impl World {
    fn command(&self, args: &[&str]) -> Command {
        let path = std::env::var("PATH").unwrap_or_default();
        let mut command = own_home::command(env!("CARGO_BIN_EXE_writfold"));
        command
            .arg("kb")
            .args(args)
            .arg("--kb")
            .arg(&self.kb)
            .current_dir(&self.code)
            .env("HOME", &self.base)
            .env("USER", "avexley")
            .env("ACME_DEPLOY_TOKEN", "plainwordvalue")
            .env_remove("XDG_CONFIG_HOME")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env_remove("WRITFOLD_SESSION")
            .env_remove("WRITFOLD_KB")
            .env(
                "PATH",
                format!("{}:{path}", self.base.join("bin").display()),
            );
        command
    }

    /// The verb's exit code, its output and its errors.
    fn kb(&self, args: &[&str]) -> TestResult<(i32, String, String)> {
        let out = self.command(args).output()?;
        Ok((
            out.status.code().ok_or("killed")?,
            String::from_utf8(out.stdout)?,
            String::from_utf8(out.stderr)?,
        ))
    }

    /// The stored drafts.
    fn drafts(&self) -> TestResult<Vec<serde_json::Value>> {
        let Ok(entries) = std::fs::read_dir(self.kb.join(".git/writfold/reports")) else {
            return Ok(Vec::new());
        };
        let mut all = Vec::new();
        for entry in entries {
            all.push(serde_json::from_str(&std::fs::read_to_string(
                entry?.path(),
            )?)?);
        }
        Ok(all)
    }

    fn sent_nothing(&self) -> bool {
        !self.base.join("sent").exists()
    }
}

/// A draft whose fault is told apart by `got`.
fn draft<'a>(session: &'a str, got: &'a str) -> Vec<&'a str> {
    vec![
        "report",
        "draft",
        "--about",
        "kb find",
        "--kind",
        "bug",
        "--session",
        session,
        "--title",
        "a short title",
        "--expected",
        "3 rows",
        "--got",
        got,
    ]
}

fn id_of(out: &str) -> TestResult<String> {
    let line = out.lines().find(|l| l.starts_with("report "));
    let id = line.and_then(|l| l.split(' ').nth(1));
    Ok(id
        .ok_or_else(|| format!("no report row in {out}"))?
        .to_owned())
}

#[test]
fn each_verb_answers_with_its_row_and_trailer() -> TestResult {
    let w = world()?;
    let (code, out, _) = w.kb(&draft("s1", "two rows"))?;
    assert_eq!(code, 0, "{out}");
    let id = id_of(&out)?;
    assert!(
        out.contains("[draft] kb find · bug: a short title !local"),
        "{out}"
    );
    assert!(out.contains("field: seen=1 session=s1 "), "{out}");
    assert!(
        out.contains(&format!(
            "next: the operator reads it: writfold kb reports show {id}"
        )),
        "{out}"
    );
    assert!(out.contains("nothing was sent"), "{out}");
    assert!(
        out.lines()
            .last()
            .is_some_and(|l| l.starts_with("# coverage=")),
        "{out}"
    );

    let (_, again, _) = w.kb(&draft("s2", "two rows"))?;
    assert!(
        again.contains("field: seen=2 ") && again.contains("no second draft"),
        "{again}"
    );
    let (code, list, _) = w.kb(&["reports"])?;
    assert_eq!((code, w.drafts()?.len()), (0, 1), "{list}");
    assert!(list.contains("reports=1"), "{list}");

    // `--posted` is the body alone, and `show` holds those bytes whole.
    let (code, posted, _) = w.kb(&["reports", "show", &id, "--posted"])?;
    assert_eq!(code, 0);
    assert!(posted.starts_with("about: kb find\n"), "{posted}");
    assert!(
        posted.ends_with("A person read this report before it was posted.\n"),
        "{posted}"
    );
    let (_, shown, _) = w.kb(&["reports", "show", &id])?;
    assert!(shown.contains(&posted), "{shown}");
    assert!(shown.contains("title: kb find: a short title\n"), "{shown}");
    assert!(
        shown.contains("gh issue create --repo writfold-dev/writfold"),
        "{shown}"
    );

    let (code, sent, _) = w.kb(&["reports", "sent", &id, "--ref", "https://example.invalid/9"])?;
    assert_eq!(code, 0, "{sent}");
    assert!(
        sent.contains("[sent]") && sent.contains("issue=https://example.invalid/9"),
        "{sent}"
    );
    let (code, _, err) = w.kb(&["reports", "drop", &id])?;
    assert_eq!(code, 3, "{err}");
    let (_, after, _) = w.kb(&draft("s3", "two rows"))?;
    assert!(
        after.contains("already sent as https://example.invalid/9"),
        "{after}"
    );

    let (_, other, _) = w.kb(&draft("s1", "no rows at all"))?;
    let (code, dropped, _) = w.kb(&["reports", "drop", &id_of(&other)?])?;
    assert_eq!(code, 0, "{dropped}");
    assert!(dropped.contains("[dropped]"), "{dropped}");
    assert!(w.sent_nothing());
    Ok(())
}

#[test]
fn a_draft_is_refused_whole_never_cut() -> TestResult {
    let w = world()?;
    let long = "x".repeat(601);
    let title = "t".repeat(101);
    for (flag, value) in [
        ("--got", long.as_str()),
        ("--expected", long.as_str()),
        ("--title", title.as_str()),
        ("--got", "red \u{1b}[31m text"),
        ("--expected", "hidden \u{202e} order"),
        ("--model", "avexley"),
        ("--harness", "has spaces"),
    ] {
        let mut args = draft("s1", "two rows");
        match args.iter().position(|a| *a == flag) {
            Some(at) => args[at + 1] = value,
            None => args.extend([flag, value]),
        }
        let (code, out, err) = w.kb(&args)?;
        assert_eq!(code, 3, "{flag} {value:?}: {out}{err}");
    }
    let mut args = draft("s1", "two rows");
    args[5] = "praise";
    assert_eq!(w.kb(&args)?.0, 1);
    assert_eq!(w.kb(&["reports", "show", "0123456789abcdef"])?.0, 3);
    assert_eq!(w.kb(&["reports", "show", "../x"])?.0, 1);
    assert!(w.drafts()?.is_empty());
    Ok(())
}

/// `--harness` and `--model` stand in the body outside a fence, and `--about`
/// in the title: each is a plain name or nothing is stored.
#[test]
fn a_name_that_could_render_is_refused() -> TestResult {
    let w = world()?;
    for flag in ["--harness", "--model", "--about"] {
        for value in [
            "cli\nsecond line",
            "```` out",
            "@octocat",
            "llm.acme.internal",
            "10.1.2.3",
        ] {
            // `--about` takes dots: a dotted name goes to the title, redacted.
            if flag == "--about" && !value.contains(['\n', '`', '@']) {
                continue;
            }
            let mut args = draft("s1", "two rows");
            match args.iter().position(|a| *a == flag) {
                Some(at) => args[at + 1] = value,
                None => args.extend([flag, value]),
            }
            let (code, out, err) = w.kb(&args)?;
            assert_eq!(code, 3, "{flag} {value:?}: {out}{err}");
        }
    }
    assert!(w.drafts()?.is_empty());
    let mut args = draft("s1", "two rows");
    args[3] = "llm.acme.internal";
    args.extend(["--model", "claude-opus-4-20250514"]);
    let (code, out, err) = w.kb(&args)?;
    assert_eq!(code, 0, "{err}");
    assert!(
        out.contains("other · bug: <host-1>: a short title"),
        "{out}"
    );
    Ok(())
}

#[test]
fn a_session_drafts_five_faults_and_no_sixth() -> TestResult {
    let w = world()?;
    for got in ["one", "two", "three", "four", "five"] {
        assert_eq!(w.kb(&draft("s1", got))?.0, 0, "{got}");
    }
    let (code, _, err) = w.kb(&draft("s1", "six"))?;
    assert_eq!(code, 3, "{err}");
    assert!(err.contains("tell the operator"), "{err}");
    // A repeat is not a sixth, and another session has its own five.
    assert_eq!(w.kb(&draft("s1", "one"))?.0, 0);
    assert_eq!(w.kb(&draft("s2", "six"))?.0, 0);
    assert_eq!(w.drafts()?.len(), 6);
    Ok(())
}

#[test]
fn a_kb_may_take_no_drafts() -> TestResult {
    let w = world()?;
    let file = w.kb.join(".writfold/reports.toml");
    std::fs::create_dir_all(w.kb.join(".writfold"))?;
    std::fs::write(&file, "schema = \"writfold-reports/1\"\ndraft = false\n")?;
    let (code, _, err) = w.kb(&draft("s1", "two rows"))?;
    assert_eq!(code, 3, "{err}");
    assert!(err.contains("takes no report drafts"), "{err}");
    let (_, policy, _) = w.kb(&["policy"])?;
    assert!(policy.contains(".writfold/reports.toml"), "{policy}");
    // A file that cannot be read as settings refuses too.
    std::fs::write(&file, "draft = false\n")?;
    assert_eq!(w.kb(&draft("s1", "two rows"))?.0, 3);
    std::fs::write(&file, "schema = \"writfold-reports/1\"\ndraft = true\n")?;
    assert_eq!(w.kb(&draft("s1", "two rows"))?.0, 0);
    Ok(())
}

#[test]
fn a_draft_holds_none_of_what_this_machine_knows() -> TestResult {
    let w = world()?;
    let (_, list, _) = w.kb(&["find", "--kind", "asset"])?;
    let asset = (list.lines())
        .find_map(|l| l.strip_prefix("asset "))
        .and_then(|l| l.split(' ').next())
        .ok_or_else(|| format!("no asset in {list}"))?;
    let code = w.code.display().to_string();
    let private = [
        asset,
        "rotate-vault-keys",
        "vexley-upstream",
        "git@git.vexley.test:pay/ledger-core.git",
        "Ada Vexley",
        "ada@vexley.test",
        "avexley",
        "zebra-payments",
        "plainwordvalue",
        "anotherplainword",
        "Quentin Moss",
    ];
    let text = private.join(" , ");
    let got = format!("at {code}/src/ledger.rs: {text}");
    let mut args = draft("s1", &got);
    args.extend(["--repro", &text]);
    args[9] = asset;
    args[11] = "ada@vexley.test asked";
    let (exit, out, err) = w.kb(&args)?;
    assert_eq!(exit, 0, "{out}{err}");
    let file =
        w.kb.join(format!(".git/writfold/reports/{}.json", id_of(&out)?));
    let stored = std::fs::read_to_string(file)?.to_lowercase();
    for name in private.into_iter().chain([w.base.to_str().ok_or("utf-8")?]) {
        assert!(!stored.contains(&name.to_lowercase()), "{name} in {stored}");
    }
    Ok(())
}

#[test]
fn two_drafts_of_one_fault_at_once_make_one_file() -> TestResult {
    let w = world()?;
    // The index is built first, so the two race on the draft.
    assert_eq!(w.kb(&["reports"])?.0, 0);
    let spawn = |session| w.command(&draft(session, "two rows")).spawn();
    let (mut a, mut b) = (spawn("s1")?, spawn("s2")?);
    assert!(a.wait()?.success() && b.wait()?.success());
    let all = w.drafts()?;
    assert_eq!(all.len(), 1);
    let seen = all.first().and_then(|r| r["seen"].as_array()).map(Vec::len);
    assert_eq!(seen, Some(2));
    Ok(())
}

/// A send whose issue was deleted leaves its draft `sending`: the operator's
/// word settles it (`Life.report`: sending to sent).
#[test]
fn a_draft_left_sending_is_settled_by_the_operators_word() -> TestResult {
    let w = world()?;
    let (_, out, _) = w.kb(&draft("s1", "two rows"))?;
    let id = id_of(&out)?;
    let file =
        w.kb.join(".git/writfold/reports")
            .join(format!("{id}.json"));
    let record = std::fs::read_to_string(&file)?;
    let sending = record.replace("\"state\": \"draft\"", "\"state\": \"sending\"");
    assert_ne!(sending, record, "{record}");
    std::fs::write(&file, sending)?;
    let (code, _, why) = w.kb(&["reports", "drop", &id])?;
    assert_ne!(code, 0, "a draft being sent is not dropped: {why}");
    let at = "https://github.com/writfold-dev/writfold/issues/9";
    let (code, said, why) = w.kb(&["reports", "sent", &id, "--ref", at])?;
    assert_eq!(code, 0, "{why}");
    assert!(said.contains("[sent]"), "{said}");
    Ok(())
}

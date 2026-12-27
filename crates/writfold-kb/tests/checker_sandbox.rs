//! What an answer says of a checker that ran in the sandbox, or that was
//! left out because a session can write its folder (#1280). The child is
//! this test binary with a fake checker on `PATH`; no real network.
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use writfold_kb::stale::checker::Checkers;
use writfold_kb::stale::checker::verb::CheckerVerb;
use writfold_kb::{Request, Verb};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const CHILD: &str = "WRITFOLD_KB_SANDBOX_CHILD";
const NOW: i64 = 1_794_355_200;
const KIND: &str = "schema = \"writfold-source/1\"\nkind = \"src\"\nfreshness = \"checked\"\nchecker = \"fake-src\"\nfields = [\"path\"]\n";

fn checker(status: &str) -> String {
    format!(
        "#!/bin/sh\nwhile IFS= read -r line; do\n  id=$(printf '%s' \"$line\" | sed -n 's/.*\"id\":\"\\([^\"]*\\)\".*/\\1/p')\n  case \"$line\" in\n  *describe*) echo '{{\"v\":1,\"name\":\"fake-src\",\"version\":\"1\",\"kinds\":[\"src\"],\"ops\":[\"check\",\"make\"],\"token_versions\":[1]}}' ;;\n  *) echo \"{{\\\"v\\\":1,\\\"id\\\":\\\"$id\\\",\\\"status\\\":\\\"{status}\\\"}}\" ;;\n  esac\ndone\n"
    )
}

fn put(path: &Path, text: &str) -> TestResult {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)?;
    Ok(())
}

fn install(bin: &Path, status: &str) -> TestResult {
    let file = bin.join("writfold-check-fake-src");
    put(&file, &checker(status))?;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))?;
    Ok(())
}

fn request(kb: &Path, verb: Verb, checkers: Checkers) -> Request {
    let mut request = Request {
        verb,
        kb: Some(kb.to_path_buf()),
        cwd: kb.to_path_buf(),
        budget: writfold_kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: Some(NOW),
        probe: |_| {},
        contain: Default::default(),
    };
    request.contain.checkers = checkers;
    request
}

fn stale() -> Verb {
    Verb::Stale {
        scope: None,
        offline: false,
        cached: false,
    }
}

fn boxed() -> Checkers {
    Checkers::Sandboxed {
        network: Vec::new(),
        tools: Default::default(),
    }
}

#[test]
fn child() -> TestResult {
    let Ok(dir) = std::env::var(CHILD) else {
        return Ok(());
    };
    let (kb, bin) = (Path::new(&dir).join("kb"), Path::new(&dir).join("bin"));
    // As in a terminal: stored as fresh.
    writfold_kb::run(&request(&kb, stale(), Checkers::Free))?;
    if writfold_runtime::contain::available() {
        install(&bin, "gone")?;
        let out = writfold_kb::run(&request(&kb, stale(), boxed()))?.text;
        assert!(out.contains("1 of them not what is stored"), "{out}");
    }
    // Now a session can write the checker's folder.
    writfold_runtime::git::host::fence(&bin, false);
    let why = format!(
        "writfold-check-fake-src was left out: its folder {} is one a session can write",
        bin.display()
    );
    let list = Verb::Checker(CheckerVerb::List);
    let out = writfold_kb::run(&request(&kb, list, Checkers::Free))?.text;
    assert!(out.contains(&why), "{out}");
    let make = Verb::Checker(CheckerVerb::Make {
        kind: "src".into(),
        fields: Vec::new(),
    });
    let refused = writfold_kb::run(&request(&kb, make, Checkers::Free));
    assert!(refused.is_err_and(|e| e.to_string().contains(&why)));
    let line = writfold_kb::stale::checker::absent_line(&kb).unwrap_or_default();
    assert!(
        line.contains(&why) && !line.contains("not on PATH"),
        "{line}"
    );
    std::fs::remove_file(kb.join(".git/writfold/index.db")).ok();
    let out = writfold_kb::run(&request(&kb, stale(), Checkers::Free))?.text;
    assert!(out.contains(&why), "{out}");
    Ok(())
}

#[test]
fn an_answer_says_what_the_sandbox_and_a_left_out_checker_change() -> TestResult {
    let dir = writfold_runtime::testdir::Dir::new("checker-sandbox")?;
    let at = std::fs::canonicalize(dir.path())?;
    let kb = at.join("kb");
    put(&kb.join(".writfold/sources/src.toml"), KIND)?;
    put(
        &kb.join("notes/sources.md"),
        "# Sources\n\n\u{27e6}cite kind=src path=a.c\u{27e7}\n",
    )?;
    std::fs::create_dir_all(kb.join("inventory/assets"))?;
    for args in [
        &["init", "-q"][..],
        &["add", "-A"],
        &["commit", "-q", "-m", "kb"],
    ] {
        let ok = writfold_runtime::testdir::command("git")
            .arg("-C")
            .arg(&kb)
            .args(["-c", "user.email=t@example.invalid", "-c", "user.name=t"])
            .args(args)
            .status()?
            .success();
        assert!(ok, "git {args:?}");
    }
    install(&at.join("bin"), "fresh")?;
    let path = format!(
        "{}:{}",
        at.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let ran = Command::new(std::env::current_exe()?)
        .args(["--exact", "child", "--nocapture", "--test-threads", "1"])
        .env(CHILD, &at)
        .env("PATH", path)
        .output()?;
    let said = String::from_utf8_lossy(&ran.stdout).into_owned();
    assert!(ran.status.success(), "{said}");
    Ok(())
}

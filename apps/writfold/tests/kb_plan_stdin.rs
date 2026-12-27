//! `plan set --from -` reads the template from standard input; a pipe given
//! by name is refused, and the refusal says so.
mod own_home;
use std::io::Write;
use std::path::Path;
use std::process::{Output, Stdio};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

const WRITFOLD: &str = env!("CARGO_BIN_EXE_writfold");

/// `writfold kb ARGS` in `kb`, with `input` on standard input.
fn kb(kb: &Path, args: &[&str], input: &str) -> Result<Output> {
    let mut child = own_home::command(WRITFOLD)
        .arg("kb")
        .args(args)
        .current_dir(kb)
        .env("WRITFOLD_KB", kb)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // A refusal can end the program before it has read.
    let _written = (child.stdin.take().ok_or("no stdin")?).write_all(input.as_bytes());
    Ok(child.wait_with_output()?)
}

struct Root(std::path::PathBuf);

impl Drop for Root {
    fn drop(&mut self) {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "best-effort cleanup of a temp dir"
        )]
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_template_comes_on_standard_input_and_not_from_a_pipe_by_name() -> Result {
    let dir = std::env::temp_dir().join(format!("writfold-plan-stdin-{}", std::process::id()));
    let _gone = Root(dir.clone());
    let root = dir.as_path();
    std::fs::create_dir_all(root.join("inventory/assets"))?;
    for args in [
        &["init", "-q"][..],
        &["commit", "-q", "--allow-empty", "-m", "f"],
    ] {
        let git = own_home::command("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .current_dir(root)
            .status()?;
        assert!(git.success(), "git {args:?}");
    }
    let new = [
        "checkpoint",
        "--new-run",
        "--project",
        "demo",
        "--task",
        "t",
    ];
    let out = kb(root, &[&new[..], &["--note", "n"]].concat(), "")?;
    let said = String::from_utf8(out.stdout)?;
    let run = (said.split_whitespace().nth(1)).ok_or("no run")?;
    std::fs::create_dir_all(root.join(".writfold/gates"))?;
    std::fs::write(
        root.join(".writfold/gates/unit.toml"),
        "schema = \"writfold-gate/1\"\nid = \"unit\"\nversion = 1\nclass = \"mechanical\"\nargv = [\"true\"]\ntimeout_seconds = 60\nscope = [\"**\"]\n",
    )?;
    let template =
        "schema = \"writfold-plan/1\"\nname = \"piped\"\nsteps = [\n  \"the-one-step: unit\",\n]\n";
    let by_name = kb(
        root,
        &["plan", "set", "--run", run, "--from", "/dev/stdin"],
        template,
    )?;
    let why = String::from_utf8(by_name.stderr)?;
    assert_ne!(by_name.status.code(), Some(0), "{why}");
    assert!(why.contains("use --from - to read standard input"), "{why}");
    let set = kb(
        root,
        &["plan", "set", "--run", run, "--from", "-"],
        template,
    )?;
    let said = String::from_utf8(set.stdout)? + &String::from_utf8(set.stderr)?;
    assert_eq!(set.status.code(), Some(0), "{said}");
    assert!(said.contains("--from -"), "{said}");
    assert!(said.contains("the-one-step"), "{said}");
    Ok(())
}

//! The KB verbs read through a reader that takes only a regular file, of at
//! most 16 MiB where it parses one (#1568): a pipe holds nothing up, and a
//! file too large to read is said to be, not taken for absent.
mod own_home;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::time::Duration;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Run `writfold kb ARGS` on `kb`, and end it if it has not answered.
fn kb(kb: &Path, args: &[&str]) -> Result<Output> {
    let mut command = own_home::command(env!("CARGO_BIN_EXE_writfold"));
    command.arg("kb").args(args).arg("--kb").arg(kb);
    command.current_dir(kb).env_remove("WRITFOLD_SESSION");
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn()?;
    for _ in 0..1200 {
        if child.try_wait()?.is_some() {
            return Ok(child.wait_with_output()?);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    child.kill()?;
    child.wait()?;
    Err(format!("{args:?} did not end").into())
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A KB with one run: its scratch folder, its root and the run.
fn with_a_run(name: &str) -> Result<(Scratch, PathBuf, String)> {
    let dir = std::env::temp_dir().join(format!("writfold-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let scratch = Scratch(dir);
    let root = scratch.0.join("kb");
    fs::create_dir_all(root.join("alpha"))?;
    fs::create_dir_all(root.join("inventory/assets"))?;
    fs::write(root.join("alpha/STATUS.md"), "# alpha\n")?;
    let git = own_home::command("git")
        .args(["init", "-q"])
        .arg(&root)
        .status()?;
    assert!(git.success());
    let args = [
        "checkpoint",
        "--new-run",
        "--project",
        "alpha",
        "--task",
        "t",
        "--note",
        "first",
    ];
    let made = kb(&root, &args)?;
    assert!(made.status.success(), "{made:?}");
    let mut run_dir = None;
    for entry in fs::read_dir(root.join("runs"))? {
        let path = entry?.path();
        if path.join("manifest.json").is_file() {
            run_dir = Some(path.strip_prefix(&root)?.to_string_lossy().into_owned());
            break;
        }
        if path.is_dir() {
            for child in fs::read_dir(&path)? {
                let cpath = child?.path();
                if cpath.join("manifest.json").is_file() {
                    run_dir = Some(cpath.strip_prefix(&root)?.to_string_lossy().into_owned());
                    break;
                }
            }
        }
    }
    let run_dir = run_dir.ok_or("no run")?;
    Ok((scratch, root, run_dir))
}

#[test]
fn a_checkpoint_file_too_large_to_read_is_said_to_be() -> Result {
    let (_scratch, root, run_dir) = with_a_run("plain-large")?;
    let cp_dir = root.join(&run_dir).join("checkpoints");
    let entries = fs::read_dir(&cp_dir)?.next().ok_or("no entry")??.path();
    fs::File::options()
        .write(true)
        .open(&entries)?
        .set_len((16 << 20) + 1)?;
    let out = kb(&root, &["resume"])?;
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(said.contains("larger than 16 MiB"), "{said}");
    assert_eq!(fs::metadata(&entries)?.len(), (16 << 20) + 1);
    Ok(())
}

#[test]
fn a_pipe_where_a_file_is_read_holds_nothing_up() -> Result {
    let (_scratch, root, run_dir) = with_a_run("plain-pipe")?;
    let entries = format!("{run_dir}/checkpoint.md");
    let places = [
        ".git/writfold/current-run",
        &entries,
        ".writfold/runs.toml",
        "inventory/assets/one.json",
    ];
    for place in places {
        let at = root.join(place);
        fs::create_dir_all(at.parent().ok_or("parent")?)?;
        let held = fs::read(&at).ok();
        if held.is_some() {
            fs::remove_file(&at)?;
        }
        let made = own_home::command("mkfifo").arg(&at).status()?;
        assert!(made.success(), "mkfifo");
        for args in [&["brief"][..], &["resume"], &["checkpoint", "--note", "x"]] {
            kb(&root, args).map_err(|why| format!("{place}: {why}"))?;
        }
        fs::remove_file(&at)?;
        if let Some(bytes) = held {
            fs::write(&at, bytes)?;
        }
    }
    Ok(())
}

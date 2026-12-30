//! A last word that cannot be written is dropped, and the program ends with
//! the code it would have had (#1548): each place that says one, once with a
//! standard error that works and once with one that takes nothing.
use std::path::Path;
use std::process::Stdio;
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn ran(kb: &Path, args: &[&str], full: bool) -> TestResult<(Option<i32>, String)> {
    let mut command = writfold_runtime::testdir::command(env!("CARGO_BIN_EXE_writfold-agent"));
    command
        .env("HOME", kb.with_file_name("home"))
        .env_remove("XDG_CONFIG_HOME")
        .env("TMPDIR", kb.with_file_name("tmp"))
        .env("OPENAI_API_KEY", "not-a-key")
        .env("OPENAI_BASE_URL", "http://127.0.0.1:9/v1")
        .current_dir(kb)
        .args(args)
        .stdin(Stdio::null());
    if full {
        let full = std::fs::OpenOptions::new().write(true).open("/dev/full")?;
        command.stderr(full);
    }
    let out = command.output()?;
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    Ok((out.status.code(), said))
}

#[test]
fn a_dead_standard_error_changes_no_exit_code() -> TestResult {
    let dir = Dir::new("agent-last-word")?;
    for folder in ["kb/inventory/assets", "home/.config/writfold", "tmp"] {
        std::fs::create_dir_all(dir.join(folder))?;
    }
    let kb = std::fs::canonicalize(dir.join("kb"))?;
    let git = writfold_runtime::testdir::command("git")
        .arg("-C")
        .arg(&kb)
        .args(["init", "-q"])
        .status()?;
    assert!(git.success());
    let script = dir.join("script.json");
    std::fs::write(&script, r#"{"prompt": "go", "turns": [["done"]]}"#)?;
    let script = script.display().to_string();
    // A recording that no request is equal to, and an answer.
    let answer = include_str!("../src/provider/fixtures/text.sse");
    let recording = dir.join("recording.jsonl");
    let line = serde_json::json!({"request": "{}", "response": answer});
    std::fs::write(&recording, format!("{line}\n"))?;
    let recording = recording.display().to_string();
    let not_a_journal = dir.join("not-a-journal.txt");
    std::fs::write(&not_a_journal, "not json\n")?;
    let not_a_journal = not_a_journal.display().to_string();
    // What each says, and how it is made to say it.
    let cases: [(&str, &[&str]); 7] = [
        ("writfold: ", &["--kb", "no-such-folder", "--prompt", "go"]),
        ("(--kb)", &["--kb", ".", "--script", &script]),
        ("usage: writfold sessions count", &["sessions", "nothing"]),
        // A file that is no journal.
        ("could not be read", &["sessions", "count", &not_a_journal]),
        (
            "--method is key or chatgpt",
            &["login", "--method", "bogus"],
        ),
        (
            "writfold: replay:",
            &[
                "--kb",
                ".",
                "--model",
                "openai",
                "--replay-provider",
                &recording,
                "--replay-lenient",
                "--prompt",
                "go",
            ],
        ),
        ("is not one", &["--kb", ".", "--prompt", "go"]),
    ];
    // The last: an effort the model does not take, set by hand.
    let settings = "schema = \"writfold-harness/1\"\n[model]\neffort = \"nonsense\"\n";
    for (at, (says, args)) in cases.iter().enumerate() {
        if at == 6 {
            std::fs::write(dir.join("home/.config/writfold/harness.toml"), settings)?;
        }
        let (code, said) = ran(&kb, args, false)?;
        assert!(said.contains(says), "{args:?}: {code:?}: {said}");
        let (dead, _) = ran(&kb, args, true)?;
        assert_eq!(dead, code, "{args:?}: {said}");
    }
    Ok(())
}

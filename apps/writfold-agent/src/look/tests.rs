use super::*;
use crate::tools::kb::reads::reads;
use std::path::PathBuf;
use std::process::Command;

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

fn run(at: &Path, args: &[&str]) -> Result<String, String> {
    let done = Command::new("git")
        .arg("-C")
        .arg(at)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(args)
        .output()
        .map_err(|why| why.to_string())?;
    match done.status.success() {
        true => Ok(String::from_utf8_lossy(&done.stdout).into_owned()),
        false => Err(String::from_utf8_lossy(&done.stderr).into_owned()),
    }
}

/// A repository with four committed files.
fn repo(name: &str) -> Result<Dir, Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("wfa-look-{name}-{}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;
    let dir = Dir(dir.canonicalize()?);
    run(&dir.0, &["init", "-q"])?;
    std::fs::write(dir.0.join("edited.txt"), "one\ntwo\nthree\nfour\n")?;
    std::fs::write(dir.0.join("deleted.txt"), "-- gone\n")?;
    std::fs::write(dir.0.join("old name.txt"), "a\nb\nc\nd\ne\nf\n")?;
    std::fs::write(dir.0.join("mode.sh"), "x\n")?;
    run(&dir.0, &["add", "-A"])?;
    run(&dir.0, &["commit", "-q", "-m", "base"])?;
    Ok(dir)
}

#[test]
fn each_kind_of_change_is_shown_with_its_line_numbers() -> TestResult {
    let dir = repo("kinds")?;
    let at = &dir.0;
    std::fs::write(at.join("edited.txt"), "one\n++ TWO\nthree\nfour\nfive\n")?;
    std::fs::remove_file(at.join("deleted.txt"))?;
    run(at, &["mv", "old name.txt", "new name.txt"])?;
    std::fs::write(at.join("added.txt"), "\tx\n")?;
    run(at, &["add", "added.txt"])?;
    std::fs::write(at.join("notes.md"), "n1\nn2\n")?;
    std::fs::write(at.join("blob"), [0_u8, 1, 2])?;
    let page = diff(at)?;
    let head = run(at, &["rev-parse", "--short", "HEAD"])?;
    assert_eq!(
        page.title,
        format!(
            "HEAD {} against the work tree · 4 files · +3 −2 · 2 untracked",
            head.trim()
        )
    );
    assert_eq!(
        page.rows,
        [
            "",
            "added.txt · new",
            "1 +     x",
            "",
            "deleted.txt · deleted",
            // A line that looks like a header is still a line.
            "1 - -- gone",
            "",
            "edited.txt",
            "2 - two",
            "2 + ++ TWO",
            "5 + five",
            "",
            "old name.txt → new name.txt",
            "",
            "blob · untracked, not shown",
            "",
            "notes.md · untracked · 2 lines",
            "1 + n1",
            "2 + n2",
        ]
    );
    Ok(())
}

#[test]
fn no_program_the_work_tree_selects_is_run() -> TestResult {
    let dir = repo("programs")?;
    let at = &dir.0;
    let marker = at.join(".git").join("ran");
    let program = at.join(".git").join("program.sh");
    std::fs::write(
        &program,
        format!("echo ran >> '{}'\ncat\n", marker.display()),
    )?;
    let program = format!("sh '{}'", program.display());
    for key in ["diff.evil.command", "diff.evil.textconv", "core.fsmonitor"] {
        run(at, &["config", key, &program])?;
    }
    std::fs::write(at.join(".gitattributes"), "* diff=evil filter=evil\n")?;
    std::fs::write(at.join("edited.txt"), "one\n")?;
    // The set-up is real: a plain diff runs them.
    let plain = Command::new("git").arg("-C").arg(at).arg("diff").output()?;
    assert!(marker.exists(), "{plain:?}");
    std::fs::remove_file(&marker)?;
    let page = diff(at)?;
    assert!(page.rows.contains(&"2 - two".to_owned()), "{page:?}");
    assert!(!marker.exists(), "a program ran");
    // A filter whose program is a file of the work tree refuses the page.
    std::fs::write(
        at.join("filter.sh"),
        std::fs::read(at.join(".git/program.sh"))?,
    )?;
    run(at, &["config", "filter.evil.clean", "sh filter.sh"])?;
    let said = diff(at).err().unwrap_or_default();
    assert!(said.contains("inside the work tree"), "{said}");
    assert!(!marker.exists(), "a program ran");
    Ok(())
}

#[test]
fn nothing_to_show_is_said_in_a_line() -> TestResult {
    let dir = repo("same")?;
    let said = diff(&dir.0).err().unwrap_or_default();
    assert!(said.starts_with("the work tree matches HEAD "), "{said}");
    // A link is named, never followed.
    std::os::unix::fs::symlink("/etc/hostname", dir.0.join("link"))?;
    assert_eq!(diff(&dir.0)?.rows, ["", "link · untracked, not shown"]);
    std::fs::remove_file(dir.0.join("link"))?;
    let long = "x\n".repeat(ROWS + 10);
    std::fs::write(dir.0.join("edited.txt"), long)?;
    let page = diff(&dir.0)?;
    assert_eq!(page.rows.len(), ROWS + 1);
    let last = page.rows.last().map(String::as_str).unwrap_or_default();
    assert!(last.ends_with("rows not shown: git diff HEAD"), "{last}");
    Ok(())
}

#[test]
fn only_verbs_that_read_are_run_however_they_are_typed() -> TestResult {
    let read = |line: &str| -> Result<bool, String> {
        let words = crate::tools::kb::words(line)?;
        match writfold_app::kb::args::parse(&words, PathBuf::from("/")) {
            writfold_app::kb::args::Parsed::Request(request) => Ok(reads(&request.verb)),
            _ => Err(format!("{line}: does not parse")),
        }
    };
    for line in [
        "find timeout default",
        "runs --open",
        "gate status",
        "plan status",
        "resume",
        "delta --since-mark m",
        "why x",
        "check",
        "stale --cached",
    ] {
        assert!(read(line)?, "{line}");
    }
    for line in [
        "gate run unit",
        "\"gate\" run unit",
        "plan advance",
        "resume run-1 --here",
        "delta --mark m",
        "stale --record",
        "checkpoint --note x",
    ] {
        assert!(!read(line)?, "{line}");
    }
    Ok(())
}

/// What `/kb` alone lists is what reads.
#[test]
fn the_list_of_verbs_holds_no_form_that_writes() {
    for (entry, writes) in [
        ("status <id|project>  the state of one record", false),
        ("status <id> --set STATE [--by WHO]", true),
        (
            "stale [<project>|<path>] [--offline|--cached|--record]",
            false,
        ),
        ("gate status [--run ID]", false),
        ("gate verify <receipt>", true),
        ("gate run <id> [--run ID]", true),
        ("checkpoint [--run ID | --new-run] --note TEXT", true),
        ("plan status [--run ID]", false),
        ("plan advance [--run ID]", true),
        ("frobnicate <x>", true),
    ] {
        assert_eq!(writes_or_runs(entry), writes, "{entry}");
    }
    let shown = listed(writfold_app::kb::USAGE).join("\n");
    assert!(shown.contains("gate status"), "{shown}");
    for form in ["--set", "gate run", "plan advance", "checkpoint --"] {
        // An entry starts two columns in; deeper lines only describe it.
        let entries = shown.lines().filter(|l| !l.starts_with("   "));
        let lines: Vec<&str> = entries.filter(|l| l.contains(form)).collect();
        assert!(lines.is_empty(), "{form}: {lines:?}");
    }
}

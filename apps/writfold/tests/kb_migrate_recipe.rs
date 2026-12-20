//! The migration page (`docs/guide/migrating-hooks.md`, #728) is run: its
//! rehearsal script succeeds, every `$ writfold` line on the page is a
//! command the script runs (and every command it runs is on the page),
//! every `writfold` command named in running text is one of those, and the
//! output the page shows is what the script printed.
use std::path::Path;
use std::process::Command;

#[path = "scratch/mod.rs"]
mod scratch;
use scratch::Dir;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The commands the script shows, as written after `show `.
fn shown(script: &str) -> Vec<String> {
    (script.lines())
        .filter_map(|l| l.strip_prefix("show writfold "))
        .map(|c| format!("writfold {c}"))
        .collect()
}

#[test]
fn every_command_on_the_page_is_run_and_prints_what_the_page_shows() -> Result {
    let scratch = Dir::new("migrate")?;
    let bin = scratch.join("bin");
    std::fs::create_dir_all(&bin)?;
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_writfold"), bin.join("writfold"))?;
    let script_path = root().join("docs/guide/recipes/migrate-rehearsal.sh");
    let out = Command::new("sh")
        .arg(&script_path)
        .arg(scratch.join("run"))
        .env(
            "PATH",
            format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            ),
        )
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()?;
    let printed =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{printed}");

    let page = std::fs::read_to_string(root().join("docs/guide/migrating-hooks.md"))?;
    let script = std::fs::read_to_string(&script_path)?;
    let ran = shown(&script);
    assert!(!ran.is_empty());
    let on_page: Vec<String> = (page.lines())
        .filter_map(|l| l.strip_prefix("$ "))
        .map(str::to_owned)
        .collect();
    assert_eq!(
        on_page, ran,
        "the page's `$` lines are the script's, in order"
    );

    // A command named in running text is one the script runs.
    for span in page.split('`').skip(1).step_by(2) {
        if span.starts_with("writfold ") {
            assert!(
                ran.iter().any(|c| c.starts_with(span)),
                "`{span}` is named on the page and not run by the script"
            );
        }
    }

    // Each output line the page shows under a command was printed (the
    // time and the paths of the rehearsal are not on the page).
    let printed_lines: Vec<&str> = printed.lines().collect();
    let mut shown_lines = 0;
    for line in page.lines().filter(|l| {
        l.starts_with("site ")
            || l.starts_with("guard ")
            || l.starts_with("guard-log ")
            || l.starts_with("  owes: ")
            || l.starts_with("  mode: ")
    }) {
        let head: String = line
            .split(" !audit until")
            .next()
            .unwrap_or(line)
            .to_owned();
        assert!(
            printed_lines.iter().any(|p| p.starts_with(&head)),
            "the page shows a line the script did not print: {line}"
        );
        shown_lines += 1;
    }
    assert!(shown_lines >= 12, "{shown_lines} output lines checked");
    assert!(printed.contains("would deny"), "{printed}");
    Ok(())
}

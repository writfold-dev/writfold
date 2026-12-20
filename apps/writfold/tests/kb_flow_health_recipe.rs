//! The flow-health page (`docs/guide/flow-health.md`, #750) is run: its
//! rehearsal script succeeds with one finding of each kind, the gate
//! definition and the flow row on the page are the files the script uses,
//! every `$ writfold` line on the page is a command the script runs (in
//! order), every `writfold` command named in running text is one of those,
//! and the output lines the page shows were printed.
use std::path::Path;
use std::process::Command;

#[path = "scratch/mod.rs"]
mod scratch;
use scratch::Dir;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The first section of the output after `## heading` up to the next one.
fn section<'a>(printed: &'a str, heading: &str) -> &'a str {
    let at = format!("## {heading}");
    let rest = printed.split(&at).nth(1).unwrap_or_default();
    rest.split("\n## ").next().unwrap_or_default()
}

/// Run the rehearsal and return what it printed.
fn rehearse() -> Result<String> {
    let scratch = Dir::new("flow-health")?;
    let bin = scratch.join("bin");
    std::fs::create_dir_all(&bin)?;
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_writfold"), bin.join("writfold"))?;
    let recipes = root().join("docs/guide/recipes");
    let out = Command::new("sh")
        .arg(recipes.join("flow-health-rehearsal.sh"))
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
    Ok(printed)
}

/// The gate fails with the finding's own lines, one section per kind.
fn findings(printed: &str) {
    // One finding of each kind: the gate fails, and the stdout of the
    // gate is that command's own lines.
    for (heading, lines) in [
        (
            "a finding of lint: a rule with a key nobody reads",
            vec!["gate flow-health [failed]", "error[key.unknown]"],
        ),
        (
            "a finding of lint, as a warning: a gate nothing names",
            vec![
                "gate flow-health [failed]",
                "warning[def.unreferenced]: gate orphan",
            ],
        ),
        (
            "a finding of the self-test: sites the registrations leave out",
            vec![
                "gate flow-health [failed]",
                "site session-start        MISSING",
            ],
        ),
        (
            "a finding of the log: a rule that never matched",
            vec!["gate flow-health [failed]", "!unmatched"],
        ),
        (
            "a finding of the log: an audit whose end has passed",
            vec!["gate flow-health [failed]", "!lapsed 2020-01-31"],
        ),
        (
            "the flow is whole again",
            vec!["gate flow-health [satisfied]"],
        ),
        (
            "the flow changes: the receipt is stale",
            vec![
                "gate flow-health [stale]",
                "changed in scope: .writfold/flows/release.toml",
            ],
        ),
        (
            "a push before the gate was run",
            vec!["guard release.health [deny] git push owes: gate flow-health [open]"],
        ),
    ] {
        let body = section(printed, heading);
        for line in lines {
            assert!(body.contains(line), "{heading}: no `{line}` in\n{body}");
        }
    }
    // A finding stops at its own command: nothing after it ran.
    let lint = section(printed, "a finding of lint: a rule with a key nobody reads");
    assert!(!lint.contains("site "), "{lint}");
}

/// The page is what the script ran and printed.
fn the_page(printed: &str) -> Result {
    let recipes = root().join("docs/guide/recipes");
    let page = std::fs::read_to_string(root().join("docs/guide/flow-health.md"))?;
    // The gate and the row on the page are the files the script uses.
    let gate = std::fs::read_to_string(recipes.join("flow-health.toml"))?;
    assert!(
        page.contains(gate.trim_end()),
        "the gate on the page differs"
    );
    let rehearsal = std::fs::read_to_string(recipes.join("flow-health-rehearsal.sh"))?;
    let row = "id = \"health\"\ncommands = [\"git push\"]\nrequire = [\"gate:flow-health\"]";
    assert!(page.contains(row) && rehearsal.contains(row));

    // Each `$` line of the page is the start of a command the script
    // ran, in order.
    let ran: Vec<&str> = printed
        .lines()
        .filter_map(|l| l.strip_prefix("$ "))
        .collect();
    let mut at = 0;
    for cmd in page.lines().filter_map(|l| l.strip_prefix("$ ")) {
        let hit = ran[at..].iter().position(|r| r.starts_with(cmd));
        assert!(
            hit.is_some(),
            "`{cmd}` is on the page and not run, in order"
        );
        at += hit.unwrap_or(0);
    }
    // A command named in running text is one the script ran.
    for span in page.split('`').skip(1).step_by(2) {
        if span.starts_with("writfold ") && !span.contains("...") {
            assert!(
                ran.iter().any(|r| r.starts_with(span)) || rehearsal.contains(span),
                "`{span}` is named on the page and not run by the script"
            );
        }
    }
    // Each output line the page shows was printed.
    let mut shown = 0;
    for line in page.lines().filter(|l| {
        [
            "site ",
            "guard ",
            "guard-log ",
            "gate flow-health [",
            "warning[",
            "error[",
        ]
        .iter()
        .any(|p| l.starts_with(p))
            || l.starts_with("  why: ")
    }) {
        assert!(
            printed
                .lines()
                .any(|p| p.trim_start().starts_with(line.trim_start())),
            "the page shows a line the script did not print: {line}"
        );
        shown += 1;
    }
    assert!(shown >= 12, "{shown} output lines checked");
    Ok(())
}

#[test]
fn every_finding_fails_the_gate_with_the_commands_own_lines_and_the_page_is_what_ran() -> Result {
    let printed = rehearse()?;
    findings(&printed);
    the_page(&printed)
}

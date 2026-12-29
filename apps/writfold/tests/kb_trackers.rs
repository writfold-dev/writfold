//! Links from commit trailers through the real binary (#31): `status` and
//! `why` show the tracker items the commits behind a record name, each
//! with its commit; `uses <reference>` lists the commits naming it; a key
//! that is not counted adds nothing; "none" is said only over the whole
//! history (law U): a shallow clone, a walk cut at its limit, an unread
//! trailer or a KB outside Git say unknown; nothing derived is a link in
//! the index; and `links.toml` declares the vocabulary.
mod own_home;
use std::path::PathBuf;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Demo(PathBuf);

impl Drop for Demo {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sh(demo: &Demo, dir: &str, script: &str) -> Result<(String, i32)> {
    let path = format!(
        "{}:{}",
        demo.0.join("bin").display(),
        std::env::var("PATH").unwrap_or_default()
    );
    let out = crate::own_home::command("sh")
        .args(["-c", script])
        .current_dir(demo.0.join(dir))
        .env("PATH", path)
        .env("DEMO", &demo.0)
        .env("HOME", demo.0.join("home"))
        .env("XDG_CONFIG_HOME", demo.0.join("home"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .env_remove("WRITFOLD_KB")
        .env_remove("WRITFOLD_KB_HISTORY")
        .env_remove("WRITFOLD_SESSION")
        .env_remove("CLAUDE_ENV_FILE")
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    Ok((text, out.status.code().unwrap_or(-1)))
}

const DECISION: &str = "decision/2026-05-01-batch";
const QUIET: &str = "decision/2026-05-02-quiet";

/// A KB with a decision whose commits carry trailers (`Refs: hbr-7, #31`
/// and an uncounted `Fixes: #99`, then `Closes #44`), a ticket `HBR-7`, and
/// a second decision committed twice with no trailer.
fn demo(name: &str) -> Result<Demo> {
    let dir = std::env::temp_dir().join(format!("writfold-trk-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let d = Demo(dir.clone());
    for sub in ["bin", "home", "kb"] {
        std::fs::create_dir_all(dir.join(sub))?;
    }
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_writfold"), dir.join("bin/writfold"))?;
    let setup = r#"set -e
git init -q -b main && writfold kb init >/dev/null
mkdir -p proposals/decision ktlo/2026
d() { printf -- '---\nid: decision/%s\nkind: decision\ntitle: %s\nstatus: accepted\naccepted_author: operator/typed\ncreated: 2026-05-01\n---\n\n## Decision\n\n%s\n' "$1" "$2" "$2" > "proposals/decision/$1.md"; }
d 2026-05-01-batch 'Batch ledger writes'
d 2026-05-02-quiet 'Quiet hours'
printf -- '---\nticket: HBR-7\ntitle: Batch the writes\nstatus: open\ncreated: 2026-05-01\n---\n\n# HBR-7\n' > ktlo/2026/hbr-7-batch.md
git add -A && git commit -qm 'kb: start'
echo More. >> proposals/decision/2026-05-01-batch.md
git commit -qam 'decision: batch writes

Closes the gap between two readers.

Refs: hbr-7, #31
Fixes: #99

Co-Authored-By: A <a@b>'
echo More. >> proposals/decision/2026-05-01-batch.md
git commit -qam 'decision: a note (Refs #5)

Closes #44'
echo More. >> proposals/decision/2026-05-02-quiet.md
git commit -qam 'decision: quiet hours'
"#;
    let (text, exit) = sh(&d, "kb", setup)?;
    assert_eq!(exit, 0, "{text}");
    Ok(d)
}

fn trailer(text: &str) -> &str {
    text.lines().last().unwrap_or("")
}

#[test]
fn status_and_why_show_the_tracker_items_with_their_commits() -> Result {
    let d = demo("status")?;
    let (newer, _) = sh(&d, "kb", "git rev-parse --short=12 HEAD~1")?;
    let (older, _) = sh(&d, "kb", "git rev-parse --short=12 HEAD~2")?;
    let (newer, older) = (newer.trim(), older.trim());
    let (out, exit) = sh(&d, "kb", &format!("writfold kb status {DECISION}"))?;
    assert_eq!(exit, 0, "{out}");
    for line in [
        "tracker #31 outside the KB".to_owned(),
        format!("  via: trailer {older} Refs: decision: batch writes"),
        format!(
            "tracker #44 outside the KB\n  via: trailer {newer} Closes: decision: a note (Refs #5)"
        ),
        "tracker HBR-7 [open] HBR-7 Batch the writes @ktlo/2026/hbr-7-batch.md".to_owned(),
    ] {
        assert!(out.contains(&line), "{line}\n{out}");
    }
    // An uncounted key, the subject and prose add nothing.
    for absent in ["#99", "#5 ", "tracker #5"] {
        assert!(!out.contains(absent), "{absent}\n{out}");
    }
    assert!(trailer(&out).contains("tracker=found"), "{out}");
    let (why, _) = sh(&d, "kb", "writfold kb why 'batch ledger writes'")?;
    assert!(
        why.contains(&format!("  tracker: #44 via trailer {newer} Closes")),
        "{why}"
    );
    assert!(
        why.contains(&format!("  tracker: HBR-7 via trailer {older} Refs")),
        "{why}"
    );
    let (json, _) = sh(&d, "kb", &format!("writfold kb status {DECISION} --json"))?;
    let v: serde_json::Value = serde_json::from_str(&json)?;
    assert_eq!(v["trailer"]["tracker"], "found", "{json}");
    let rows = v["rows"].as_array().ok_or("rows")?;
    let item = rows.iter().find(|r| r["id"] == "#31").ok_or("#31")?;
    assert_eq!(item["kind"], "tracker");
    assert_eq!(item["more"][0]["trailer"], "Refs", "{item}");
    assert!(
        item["more"][0]["commit"]
            .as_str()
            .is_some_and(|c| c.starts_with(older))
    );
    // Another machine's clone, its index rebuilt, gives the same rows.
    let (other, _) = sh(
        &d,
        ".",
        &format!("git clone -q kb other && cd other && writfold kb status {DECISION}"),
    )?;
    let rows = |t: &str| -> Vec<String> {
        t.lines()
            .filter(|l| !l.starts_with('#'))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(rows(&other), rows(&out));
    Ok(())
}

#[test]
fn uses_lists_the_commits_naming_a_reference_and_at_reads_that_commit() -> Result {
    let d = demo("uses")?;
    let (out, exit) = sh(&d, "kb", "writfold kb uses '#31'")?;
    assert_eq!(exit, 0, "{out}");
    assert!(out.contains("commit "), "{out}");
    assert!(out.contains("  via: trailer Refs: #31"), "{out}");
    assert!(
        out.contains("  touched: proposal/decision/2026-05-01-batch Batch ledger writes"),
        "{out}"
    );
    let (ticket, _) = sh(&d, "kb", "writfold kb uses hbr-7")?;
    assert!(ticket.contains("  via: trailer Refs: HBR-7"), "{ticket}");
    let (none, exit) = sh(&d, "kb", "writfold kb uses '#99'")?;
    assert_eq!(exit, 2, "{none}");
    assert!(
        trailer(&none).contains("reason=unresolved-id tracker=none"),
        "{none}"
    );
    // As of the commit before `Closes #44`, history ends there.
    let (at, exit) = sh(
        &d,
        "kb",
        &format!("writfold kb status {DECISION} --at HEAD~2"),
    )?;
    assert_eq!(exit, 0, "{at}");
    assert!(at.contains("tracker #31") && !at.contains("#44"), "{at}");
    Ok(())
}

#[test]
fn none_is_said_only_over_the_whole_history() -> Result {
    let d = demo("whole")?;
    let (out, _) = sh(&d, "kb", &format!("writfold kb status {QUIET}"))?;
    assert!(trailer(&out).contains("tracker=none"), "{out}");
    assert!(!out.contains("tracker: unknown"), "{out}");
    // A walk cut at its limit: unknown, never none.
    let (cut, exit) = sh(
        &d,
        "kb",
        &format!("WRITFOLD_KB_HISTORY=1 writfold kb status {QUIET}"),
    )?;
    assert_eq!(exit, 0, "{cut}");
    assert!(trailer(&cut).contains("tracker=unknown"), "{cut}");
    assert!(cut.contains("the walk stopped at 1 commits"), "{cut}");
    // A witness holds over a cut walk.
    let (found, _) = sh(
        &d,
        "kb",
        &format!("WRITFOLD_KB_HISTORY=1 writfold kb status {DECISION}"),
    )?;
    assert!(trailer(&found).contains("tracker=found"), "{found}");
    // A shallow clone: unknown, and `why` says so on the decision.
    let (shallow, _) = sh(
        &d,
        ".",
        &format!(
            "git clone -q --depth 1 file://$DEMO/kb shallow && cd shallow && writfold kb status {QUIET} && writfold kb why 'quiet hours'"
        ),
    )?;
    assert!(shallow.contains("tracker=unknown"), "{shallow}");
    assert!(shallow.contains("a shallow clone"), "{shallow}");
    assert!(
        shallow.contains("  tracker: unknown (a shallow clone"),
        "{shallow}"
    );
    // A counted trailer naming nothing readable: unknown.
    let (unread, _) = sh(
        &d,
        "kb",
        &format!(
            "echo x >> proposals/decision/2026-05-02-quiet.md && git commit -qam 'q\n\nRefs: the design doc' && writfold kb status {QUIET}"
        ),
    )?;
    assert!(trailer(&unread).contains("tracker=unknown"), "{unread}");
    assert!(
        unread.contains("1 counted trailer(s) named nothing readable"),
        "{unread}"
    );
    Ok(())
}

#[test]
fn a_kb_outside_git_has_no_history_to_say_none() -> Result {
    let d = demo("nogit")?;
    let (out, _) = sh(
        &d,
        ".",
        &format!("cp -r kb plain && rm -rf plain/.git && cd plain && writfold kb status {QUIET}"),
    )?;
    assert!(trailer(&out).contains("tracker=unknown"), "{out}");
    assert!(out.contains("not under Git"), "{out}");
    Ok(())
}

#[test]
fn a_derived_edge_is_never_a_link_in_the_index() -> Result {
    let d = demo("edges")?;
    // The record's referrers, its impact and the index are what the files
    // say: no trailer appears among them.
    for verb in [
        format!("writfold kb uses {DECISION}"),
        format!("writfold kb impact {DECISION}"),
        "writfold kb uses HBR-7".to_owned(),
    ] {
        let (out, _) = sh(&d, "kb", &verb)?;
        let links: Vec<&str> = out
            .lines()
            .filter(|l| {
                !l.contains("via: trailer") && !l.starts_with("commit ") && !l.contains("touched:")
            })
            .filter(|l| l.contains("#31") || l.contains("#44"))
            .collect();
        assert!(links.is_empty(), "{verb}: {links:?}\n{out}");
    }
    let (verify, exit) = sh(&d, "kb", "writfold kb index verify")?;
    assert_eq!(exit, 0, "{verify}");
    Ok(())
}

#[test]
fn links_toml_declares_the_vocabulary() -> Result {
    let d = demo("links")?;
    std::fs::create_dir_all(d.0.join("kb/.writfold"))?;
    let write = |text: &str| std::fs::write(d.0.join("kb/.writfold/links.toml"), text);
    write("schema = \"writfold-links/1\"\ntrailers = [\"Fixes\"]\n")?;
    let (out, _) = sh(&d, "kb", &format!("writfold kb status {DECISION}"))?;
    assert!(
        out.contains("tracker #99") && !out.contains("tracker #31"),
        "{out}"
    );
    let (lint, exit) = sh(&d, "kb", "writfold kb lint")?;
    assert_eq!(exit, 0, "{lint}");
    write("schema = \"writfold-links/1\"\nforms = ['(']\n")?;
    let (out, exit) = sh(&d, "kb", &format!("writfold kb status {DECISION}"))?;
    assert_eq!(exit, 0, "{out}");
    assert!(trailer(&out).contains("tracker=unknown"), "{out}");
    assert!(out.contains(".writfold/links.toml"), "{out}");
    let (lint, exit) = sh(&d, "kb", "writfold kb lint")?;
    assert_eq!(exit, 2, "{lint}");
    assert!(lint.contains("links.toml"), "{lint}");
    Ok(())
}

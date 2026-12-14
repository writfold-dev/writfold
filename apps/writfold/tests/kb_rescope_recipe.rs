//! A scope change mid-run (#374) as published in
//! `docs/guide/recipes/rescope-rehearsal.sh`: a design step done on the
//! task record, the record edited (the step `[done] !stale`, the push
//! denied by `plan.fresh`: #377), the code restructured (the design gate
//! stale, a gate over an unchanged document still satisfied, the push
//! denied), the `rescope` template spliced and closed (still denied: the
//! original step relies on the record as it was), the record adopted for
//! that step (allowed again), and the record edited again (a gate's
//! `premises` stale, the push denied).
use std::path::Path;
use std::process::Command;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Run the rehearsal on the binary under test: its output, once it
/// succeeded.
fn rehearse() -> Result<String> {
    let dir = std::env::temp_dir().join(format!("writfold-rescope-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = dir.with_extension("bin");
    let _ = std::fs::remove_dir_all(&bin);
    std::fs::create_dir_all(&bin)?;
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_writfold"), bin.join("writfold"))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Command::new("sh")
        .arg(root.join("docs/guide/recipes/rescope-rehearsal.sh"))
        .arg(&dir)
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
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&bin);
    assert!(out.status.success(), "{text}");
    Ok(text)
}

#[test]
fn a_scope_change_holds_the_push_through_its_gates_and_its_done_steps() -> Result {
    let text = rehearse()?;
    let section = |n: &str| -> String {
        text.split("\n## ")
            .find(|s| s.starts_with(&format!("{n}. ")))
            .unwrap_or_default()
            .to_owned()
    };
    let cases: [(&str, &[&str]); 7] = [
        ("1", &["premise: TASK-1 [held]", "decision=allow"]),
        (
            "2",
            &[
                "!stale",
                "premise: TASK-1 [moved]",
                "owes: step change#1/design is done but no longer holds: premise TASK-1 [moved]",
                "decision=deny",
            ],
        ),
        (
            "3",
            &[
                "gate design-review [stale]",
                "why: changed in scope: src/app.txt",
                "gate design-doc [satisfied]",
                "owes: gate design-review [stale]",
                "decision=deny",
            ],
        ),
        (
            "4",
            &[
                "step change#1/implement/rescope#1/brief [current]",
                "gate brief-current [open]",
                "decision=deny",
            ],
        ),
        (
            "5",
            &[
                "step change#1/implement/rescope#1/review [done]",
                "why: no longer holds: premise TASK-1 [moved]",
                "owes: step change#1/design is done but no longer holds: premise TASK-1 [moved]",
                "decision=deny",
            ],
        ),
        ("6", &["adopted", "decision=allow"]),
        (
            "7",
            &[
                "gate brief-current [stale]",
                "premise: TASK-1 [moved]",
                "owes: gate brief-current [stale]",
                "decision=deny",
            ],
        ),
    ];
    for (n, wants) in cases {
        let s = section(n);
        for want in wants {
            assert!(s.contains(want), "case {n}: want {want:?}\n{s}");
        }
    }
    for allowed in ["1", "6"] {
        assert!(
            !section(allowed).contains("decision=deny"),
            "case {allowed}"
        );
    }
    Ok(())
}

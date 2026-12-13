//! Units per member (#375) as published in
//! `docs/guide/recipes/changed-scope-rehearsal.sh`: a scope gate running
//! `changed-scope.sh` lists the files a change touches, and a checklist
//! with `units = "each"` owes one unit per file. Three changed files owe
//! three units; a fourth makes the scope stale and, once it runs again, is
//! owed too; a deleted file is a member; a change outside the scope owes
//! nothing, covered only with `empty = "allowed"`; a base that does not
//! resolve is `partial` and gives no units.
use std::path::Path;
use std::process::Command;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Run the rehearsal on the binary under test: its output, once it
/// succeeded.
fn rehearse() -> Result<String> {
    let dir = std::env::temp_dir().join(format!("writfold-changed-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = dir.with_extension("bin");
    let _ = std::fs::remove_dir_all(&bin);
    std::fs::create_dir_all(&bin)?;
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_writfold"), bin.join("writfold"))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Command::new("sh")
        .arg(root.join("docs/guide/recipes/changed-scope-rehearsal.sh"))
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
fn every_changed_file_in_scope_is_owed_a_unit() -> Result {
    let text = rehearse()?;
    let section = |title: &str| -> String {
        text.split("\n## ")
            .find(|s| s.starts_with(title))
            .unwrap_or_default()
            .to_owned()
    };
    let cases: [(&str, &[&str]); 5] = [
        (
            "a change of three files",
            &[
                "checklist 0/3 units covered",
                "item: src/a.rs [open] src/a.rs is reviewed",
                "item: src/new.rs [open]",
            ],
        ),
        (
            "a fourth changed file",
            &[
                "gate changed [stale]",
                "why: the scope gate changed is stale",
                "checklist 0/4 units covered",
                "item: src/c.rs [open]",
            ],
        ),
        (
            "a deleted file",
            &["\"digest\": \"absent\"", "item: src/b.rs [open]"],
        ),
        (
            "a change outside the scope",
            &[
                "why: the scope has no members, and empty is not allowed",
                "gate design-review [attested] checklist 0/0 units covered",
            ],
        ),
        (
            "a base that does not resolve",
            &[
                "gate changed [failed]",
                "\"coverage\": \"partial\"",
                "checklist 0/0 units covered",
                "why: the scope gate changed is failed",
            ],
        ),
    ];
    for (title, wants) in cases {
        let got = section(title);
        for want in wants {
            assert!(got.contains(want), "{title}: {want}\n{got}");
        }
    }
    Ok(())
}

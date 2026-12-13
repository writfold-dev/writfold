//! The gate that keeps a KB conforming to its vocabulary (#279) runs as
//! published in `docs/guide/recipes/vocabulary-gate.sh`, over the files
//! `kb init --example vocabulary` writes. A conforming KB satisfies it; an
//! asset of a kind nobody declared fails it; an edit under
//! `.writfold/vocabulary/` after a pass makes the receipt stale.
use std::path::Path;
use std::process::Command;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

#[test]
fn a_conforming_kb_passes_a_misfit_fails_and_an_edited_vocabulary_makes_it_stale() -> Result {
    let dir = std::env::temp_dir().join(format!("writfold-vocab-gate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let bin = dir.with_extension("bin");
    let _ = std::fs::remove_dir_all(&bin);
    std::fs::create_dir_all(&bin)?;
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_writfold"), bin.join("writfold"))?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Command::new("sh")
        .arg(root.join("docs/guide/recipes/vocabulary-gate.sh"))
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
        .env_remove("WRITFOLD_KB")
        .env_remove("WRITFOLD_SESSION")
        .output()?;
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&bin);
    assert!(out.status.success(), "{text}");
    let section = |title: &str| -> String {
        text.split("\n## ")
            .find(|s| s.starts_with(title))
            .unwrap_or_default()
            .to_owned()
    };
    let cases = [
        ("a conforming KB", "[satisfied] mechanical pass exit=0"),
        (
            "an asset of a kind nobody declared",
            "[failed] mechanical fail exit=2",
        ),
        (
            "the vocabulary edited after a pass",
            "why: changed in scope: .writfold/vocabulary/kinds/dashboard.toml",
        ),
    ];
    for (title, want) in cases {
        let s = section(title);
        assert!(s.contains(want), "{title}: want {want:?}\n{s}");
    }
    assert!(section("the vocabulary edited after a pass").contains("[stale]"));
    assert!(!section("an asset of a kind nobody declared").contains("[satisfied]"));
    Ok(())
}

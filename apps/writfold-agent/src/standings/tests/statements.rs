//! Tests for #1677 (one operator folder, one TOML reader, one load) and
//! #1354 (statement grammar `[hold]`, `[ask]`, `[never]`, `[only]`, old key
//! refusals, tree-scoped `[[hold]]` with `in = "..."`).
use super::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn combined_toml(tree: &Path, ref_dir: &Path, work_dir: &Path) -> String {
    format!(
        r#"schema = "writfold-harness/1"
[[hold]]
scopes = [
  "network:gh issue list",
  "host:crates.io",
  "web:https://docs.rs",
  "model:gpt-6-luna",
]

[[hold]]
in = "{}"
scopes = ["read:{}", "work:{}", "send:kimi"]

[ask]
scopes = ["publish", "outside:docker run"]

[never]
scopes = ["deliver", "outside:git push", "network:curl"]

[only]
scopes = ["host:crates.io", "send:kimi"]
"#,
        tree.display(),
        ref_dir.display(),
        work_dir.display(),
    )
}

#[test]
fn one_file_combines_kept_folders_network_cmd_hosts_send_outside_web_and_model()
-> Result<(), String> {
    let dir = scratch("all-scopes");
    let home = dir.join("home");
    let (tree, other) = (dir.join("work/site"), dir.join("work/other"));
    let (ref_dir, work_dir) = (dir.join("ref/docs"), dir.join("work/lib"));
    for d in [&tree, &other, &ref_dir, &work_dir] {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let body = combined_toml(&tree, &ref_dir, &work_dir);
    let op_dir = home.join(".config/writfold");
    std::fs::create_dir_all(&op_dir).map_err(|e| e.to_string())?;
    std::fs::write(op_dir.join("harness.toml"), &body).map_err(|e| e.to_string())?;

    // Loaded in `tree`: kept folders + send:kimi are active.
    let loaded = Settings::load(Some(&op_dir), None, &tree, &tree, Some(&home))?;
    assert_eq!(loaded.standings.rules.kept.len(), 2);
    assert!(!loaded.standings.rules.kept[0].write);
    assert!(loaded.standings.rules.kept[1].write);
    assert!(
        loaded
            .standings
            .held_network_command("gh issue list --limit 5")
    );
    assert!(!loaded.standings.held_network_command("gh pr create"));
    assert!(
        loaded
            .standings
            .forbidden_network("curl https://example.com")
            .is_some()
    );
    assert!(
        loaded
            .standings
            .asked_outside("docker run alpine")
            .is_some()
    );
    assert!(
        loaded
            .standings
            .forbidden_outside("git push origin main")
            .is_some()
    );
    use writfold_core::guard::Decision;
    assert_eq!(
        loaded.standings.rules.host_decision("crates.io"),
        Decision::Pass
    );
    assert_eq!(
        loaded.standings.rules.host_decision("other.example"),
        Decision::Deny
    );
    assert_eq!(loaded.standings.rules.send_decision("kimi"), Decision::Pass);
    assert_eq!(
        loaded.standings.rules.send_decision("other"),
        Decision::Deny
    );
    assert!(loaded.standings.web_allowed("https://docs.rs"));
    let (op_models, _, _) = loaded.child_models_listed(&tree, Some(&home));
    assert_eq!(op_models.map(|m| m.len()), Some(1));

    // Loaded in `other`: tree-scoped `[[hold]]` is NOT active.
    let in_other = Settings::load(Some(&op_dir), None, &other, &other, Some(&home))?;
    assert!(in_other.standings.rules.kept.is_empty());
    assert_ne!(
        in_other.standings.rules.send_decision("kimi"),
        Decision::Pass
    );
    Ok(())
}

#[test]
fn every_old_key_is_refused_with_a_single_line_naming_the_new_spelling() {
    let cases = [
        ("[effects]\nnetwork = \"held\"\n", "[hold]"),
        ("[web]\nallow = [\"https://docs.rs\"]\n", "web:"),
        ("[outside]\nnever = [\"git push\"]\n", "outside:"),
        ("[model]\nchildren = [\"a\"]\n", "model:"),
        ("[[kept]]\ntree = \"/a\"\nread = [\"/b\"]\n", "[[hold]]"),
        ("[run]\npass = [\"gh issue list\"]\n", "network:"),
    ];
    for (body, hint) in cases {
        let text = format!("schema = \"writfold-harness/1\"\n{body}");
        let err = parse(&text).err().unwrap_or_default();
        assert!(!err.is_empty(), "old key was accepted: {body}");
        assert!(!err.contains('\n'), "refusal must be one line: {err:?}");
        assert!(
            err.contains(hint),
            "refusal missing new spelling {hint}: {err}"
        );
    }
}

#[test]
fn operator_folder_is_consistent_across_all_callers_with_and_without_xdg() {
    use writfold_runtime::contain::own::operator_dir;
    let home = Path::new("/u/op");
    let xdg = Path::new("/u/xdg");

    // Without XDG_CONFIG_HOME: every caller gives ~/.config/writfold.
    assert_eq!(
        operator_dir(Some(home), None),
        Some(PathBuf::from("/u/op/.config/writfold"))
    );
    assert_eq!(
        writfold_kb::report::operator_dir(Some(home), None),
        Some(PathBuf::from("/u/op/.config/writfold"))
    );
    assert_eq!(
        crate::auth::store::standard_path(None, Some(home.to_path_buf())),
        Some(PathBuf::from("/u/op/.config/writfold/auth.json"))
    );

    // With absolute XDG_CONFIG_HOME: every caller gives $XDG_CONFIG_HOME/writfold.
    assert_eq!(
        operator_dir(Some(home), Some(xdg)),
        Some(PathBuf::from("/u/xdg/writfold"))
    );
    assert_eq!(
        writfold_kb::report::operator_dir(Some(home), Some(xdg)),
        Some(PathBuf::from("/u/xdg/writfold"))
    );
    assert_eq!(
        crate::auth::store::standard_path(Some(xdg.to_path_buf()), Some(home.to_path_buf())),
        Some(PathBuf::from("/u/xdg/writfold/auth.json"))
    );

    // Relative XDG_CONFIG_HOME is ignored everywhere.
    let rel = Path::new("rel/cfg");
    assert_eq!(
        operator_dir(Some(home), Some(rel)),
        Some(PathBuf::from("/u/op/.config/writfold"))
    );
}

#[test]
fn stray_harness_toml_under_other_operator_folder_refuses_naming_both_paths() -> Result<(), String>
{
    let dir = scratch("stray-harness");
    let home = dir.join("home");
    let xdg = dir.join("xdg");
    let fallback = home.join(".config/writfold");
    let active = xdg.join("writfold");
    std::fs::create_dir_all(&fallback).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&active).map_err(|e| e.to_string())?;
    let stray = fallback.join("harness.toml");
    std::fs::write(&stray, "schema = \"writfold-harness/1\"\n").map_err(|e| e.to_string())?;

    let err = Settings::load(Some(&active), Some(&fallback), &dir, &dir, Some(&home))
        .err()
        .unwrap_or_default();
    assert!(
        err.contains(&stray.display().to_string())
            && err.contains(&active.join("harness.toml").display().to_string()),
        "refusal must name both paths: {err}"
    );
    Ok(())
}

#[test]
fn settings_load_reads_each_file_at_most_once_and_deduplicates_project_files() -> Result<(), String>
{
    let dir = scratch("read-once");
    let home = dir.join("home");
    let op_dir = home.join(".config/writfold");
    let tree = dir.join("work");
    let kb = dir.join("kb");
    for d in [&op_dir, &tree.join(".writfold"), &kb.join(".writfold")] {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let op_file = op_dir.join("harness.toml");
    let tree_file = tree.join(".writfold/harness.toml");
    let kb_file = kb.join(".writfold/harness.toml");
    std::fs::write(
        &op_file,
        "schema = \"writfold-harness/1\"\n[hold]\nscopes = [\"network\"]\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        &tree_file,
        "schema = \"writfold-harness/1\"\n[ask]\nscopes = [\"publish\"]\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::write(
        &kb_file,
        "schema = \"writfold-harness/1\"\n[never]\nscopes = [\"deliver\"]\n",
    )
    .map_err(|e| e.to_string())?;

    // Distinct tree and KB -> 3 files, each read once.
    let mut counts: BTreeMap<PathBuf, usize> = BTreeMap::new();
    let loaded =
        Settings::load_with_reader(Some(&op_dir), None, &tree, &kb, Some(&home), |path| {
            *counts.entry(path.to_path_buf()).or_default() += 1;
            crate::roots::file_text(path)
        })?;
    assert_eq!(counts.get(&op_file), Some(&1));
    assert_eq!(counts.get(&tree_file), Some(&1));
    assert_eq!(counts.get(&kb_file), Some(&1));
    assert_eq!(loaded.projects.len(), 2);
    assert_eq!(crate::roots::project_files(&tree, &kb).len(), 2);

    // Same tree and KB -> deduplicated to 1 project file, read once.
    let mut same_counts: BTreeMap<PathBuf, usize> = BTreeMap::new();
    let same = Settings::load_with_reader(Some(&op_dir), None, &kb, &kb, Some(&home), |path| {
        *same_counts.entry(path.to_path_buf()).or_default() += 1;
        crate::roots::file_text(path)
    })?;
    assert_eq!(same_counts.get(&op_file), Some(&1));
    assert_eq!(same_counts.get(&kb_file), Some(&1));
    assert_eq!(same.projects.len(), 1);
    assert_eq!(crate::roots::project_files(&kb, &kb).len(), 1);
    Ok(())
}

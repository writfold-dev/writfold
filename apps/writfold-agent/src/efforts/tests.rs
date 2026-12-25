//! The file of remembered efforts and the order a start reads it in (#1382).
use super::*;
use writfold_runtime::testdir::Dir;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn home(name: &str) -> Result<Dir, Box<dyn std::error::Error>> {
    let dir = Dir::new(name)?;
    std::fs::create_dir_all(dir.join(".config/writfold"))?;
    Ok(dir)
}

fn held(home: &Path) -> String {
    std::fs::read_to_string(file(home)).unwrap_or_default()
}

#[test]
fn a_line_is_added_changed_and_taken_out_and_others_are_kept() -> TestResult {
    let dir = home("efforts-file")?;
    keep(dir.path(), "gpt-6.3-astra", None)?;
    assert!(!file(dir.path()).exists(), "nothing to take out");
    keep(dir.path(), "gpt-6.3-astra", Some("high"))?;
    assert_eq!(held(dir.path()), "openai/gpt-6.3-astra high\n");
    std::fs::write(
        file(dir.path()),
        "# mine, three words\nopenai/gpt-6.3-astra high\n",
    )?;
    keep(dir.path(), "openai/gpt-6.3-astra", Some("low"))?;
    keep(dir.path(), "gpt-6.2-sol", Some("medium"))?;
    assert_eq!(
        held(dir.path()),
        "# mine, three words\nopenai/gpt-6.3-astra low\nopenai/gpt-6.2-sol medium\n"
    );
    let read = read(dir.path());
    assert_eq!(read.get("gpt-6.3-astra").map(String::as_str), Some("low"));
    assert_eq!(read.len(), 2, "{read:?}");
    keep(dir.path(), "gpt-6.3-astra", None)?;
    assert_eq!(
        held(dir.path()),
        "# mine, three words\nopenai/gpt-6.2-sol medium\n"
    );
    Ok(())
}

#[test]
fn the_declared_word_is_first_then_the_remembered_one() -> TestResult {
    let dir = home("efforts-order")?;
    let harness = dir.join(".config/writfold/harness.toml");
    keep(dir.path(), "gpt-6.3-astra", Some("high"))?;
    keep(dir.path(), "gpt-6.2-sol", Some("low"))?;
    let start = |id: &str| Kept::open(Some(dir.path())).start(id);
    assert_eq!(
        start("gpt-6.3-astra"),
        Some(("high".to_owned(), REMEMBERED))
    );
    assert_eq!(start("gpt-none-of-these"), None);
    // `[model] effort` is for its `id`, or the default, and no other.
    std::fs::write(
        &harness,
        "schema = \"writfold-harness/1\"\n[model]\neffort = \"medium\"\n",
    )?;
    assert_eq!(
        start("gpt-6.3-astra"),
        Some(("medium".to_owned(), DECLARED))
    );
    assert_eq!(start("gpt-6.2-sol"), Some(("low".to_owned(), REMEMBERED)));
    Ok(())
}

#[test]
fn a_word_the_model_does_not_take_is_not_sent_and_is_said() -> TestResult {
    let dir = home("efforts-unused")?;
    keep(dir.path(), "gpt-6.3-astra", Some("enormous"))?;
    let kept = Kept::open(Some(dir.path()));
    assert_eq!(kept.start("gpt-6.3-astra"), None);
    assert_eq!(
        kept.unused("gpt-6.3-astra").as_deref(),
        Some("the remembered effort enormous is not one gpt-6.3-astra takes: not used")
    );
    std::fs::write(
        dir.join(".config/writfold/harness.toml"),
        "schema = \"writfold-harness/1\"\n[model]\neffort = \"enormous\"\n",
    )?;
    let kept = Kept::open(Some(dir.path()));
    let said = kept.unused("gpt-6.3-astra").unwrap_or_default();
    assert!(
        said.starts_with(
            "[model] effort = \"enormous\" is not one gpt-6.3-astra takes: not used · it takes "
        ),
        "{said}"
    );
    Ok(())
}

#[test]
fn a_file_that_cannot_be_written_is_said() -> TestResult {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = home("efforts-locked")?;
    let folder = dir.join(".config/writfold");
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o500))?;
    let mut kept = Kept::open(Some(dir.path()));
    let said = kept.set("gpt-6.3-astra", Some("high"));
    std::fs::set_permissions(&folder, std::fs::Permissions::from_mode(0o700))?;
    let said = said.unwrap_or_default();
    assert!(said.starts_with("not remembered: "), "{said}");
    assert_eq!(kept.start("gpt-6.3-astra"), None);
    Ok(())
}

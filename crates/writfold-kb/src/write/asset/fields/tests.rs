//! Failure injection at the unproved collection boundary.
use super::{Chain, checked};
use crate::vocab::{self, load::load_with};
use std::fs;
use std::io;
use std::path::Path;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn partial(dir: &Path) -> io::Result<Vec<io::Result<String>>> {
    let mut names = crate::gate::discover::list(dir)?;
    names.push(Err(io::Error::other("injected partial listing")));
    Ok(names)
}

#[test]
fn a_visible_kind_needs_a_full_listing_and_a_completed_pass_on_every_file() -> TestResult {
    let root = std::env::temp_dir().join(format!("asset-fields-{}", std::process::id()));
    let kinds = root.join(vocab::KINDS);
    fs::create_dir_all(&kinds)?;
    for (name, body) in [
        ("parent", "[field.level]\ntype = \"integer\""),
        ("child", "is_a = \"parent\""),
    ] {
        let text = format!(
            "schema = \"{}\"\nkind = \"{name}\"\ndescription = \"test\"\n{body}\n",
            vocab::KIND_SCHEMA
        );
        fs::write(kinds.join(format!("{name}.toml")), text)?;
    }
    let mut full = vocab::load(&root).ok_or("no vocabulary")?;
    let part = load_with(&root, partial).ok_or("no partial vocabulary")?;
    fs::remove_dir_all(&root)?;

    let fields = ["level:integer=4".parse()?];
    let chain = Chain::of(Some(&full), "child");
    assert_eq!(chain.errors(), Some(vec![]));
    assert!(checked(Some(&full), "child", &fields).is_ok());
    let absent = chain.guard(&fields, None);
    assert!(absent.is_err_and(|e| e.to_string().contains("diagnostics unavailable")));
    let incomplete = checked(Some(&part), "child", &fields);
    assert!(incomplete.is_err_and(|e| e.to_string().contains("injected partial listing")));

    // The complete pass must cover the actual ancestor, not just the child.
    let parent = full
        .kinds
        .files
        .iter_mut()
        .find(|f| f.stem == "parent")
        .ok_or("no parent")?;
    parent.shown = "unmatched.toml".into();
    let uncovered = checked(Some(&full), "child", &fields);
    assert!(uncovered.is_err_and(|e| e.to_string().contains("diagnostics unavailable")));
    Ok(())
}

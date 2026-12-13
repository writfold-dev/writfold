//! No crate reads the proof record (#367). The unit gate's scope leaves
//! the record out (`.writfold/gates/unit.toml`), so a unit receipt taken on
//! the release commit stays satisfied on the commit that adds the record.
//! That holds only while no app, library, tool, test or fixture names
//! the record's path: this test fails as soon as one does.
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

/// The record's path, spelled so that this file does not name it.
const RECORD: &str = concat!("claims", ".json");

fn files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() && path.file_name().is_some_and(|n| n != "target") {
            files(&path, out)?;
        } else if path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

#[test]
fn no_crate_names_the_proof_record() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut all = Vec::new();
    for tree in ["apps", "crates", "tools"] {
        let start = all.len();
        files(&root.join(tree), &mut all)?;
        assert!(all.len() > start, "expected files under {tree}");
    }
    let naming: Vec<String> = (all.iter())
        .filter(|p| {
            fs::read(p).is_ok_and(|b| b.windows(RECORD.len()).any(|w| w == RECORD.as_bytes()))
        })
        .map(|p| p.display().to_string())
        .collect();
    assert!(
        naming.is_empty(),
        "these files name the proof record, which the unit gate's scope leaves out \
         (.writfold/gates/unit.toml, #367): put the record back in that scope or stop reading it: {naming:?}"
    );
    Ok(())
}

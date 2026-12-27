//! A filing (a receipt, a statement, a cover row) as another release
//! wrote it: its scope digest of another form, and its own digest sealed
//! again so that it is a valid filing.
use super::TestResult;
use sha2::{Digest as _, Sha256};
use std::path::{Path, PathBuf};

/// Rewrite the filing at `file` as one whose scope digest (`subject.<field>`)
/// is of `form`: `None` is a filing that says no form, as before forms.
/// The digest is one no present tree has.
pub fn reform(file: &Path, field: &str, form: Option<u64>) -> TestResult {
    let mut filing: serde_json::Value = serde_json::from_slice(&std::fs::read(file)?)?;
    let subject = filing.get_mut("subject").ok_or("no subject")?;
    let fields = subject.as_object_mut().ok_or("no subject")?;
    assert_eq!(fields.remove("form"), Some(serde_json::json!(2)), "{field}");
    assert!(fields.contains_key(field), "no {field}");
    fields.insert(field.into(), format!("sha256:{}", "0".repeat(64)).into());
    seal(file, filing, form)
}

/// A filing [`reform`] made, given `form`.
pub fn reform_again(file: &Path, form: u64) -> TestResult {
    let filing = serde_json::from_slice(&std::fs::read(file)?)?;
    seal(file, filing, Some(form))
}

fn seal(file: &Path, mut filing: serde_json::Value, form: Option<u64>) -> TestResult {
    if let Some(form) = form {
        filing["subject"]["form"] = form.into();
    }
    let whole = filing.as_object_mut().ok_or("no filing")?;
    whole.remove("digest");
    let canonical = writfold_kb::gate::receipt::canonical(&filing);
    let hex: String = (Sha256::digest(canonical.as_bytes()).iter())
        .map(|b| format!("{b:02x}"))
        .collect();
    filing["digest"] = format!("sha256:{hex}").into();
    std::fs::write(file, serde_json::to_vec_pretty(&filing)?)?;
    Ok(())
}

/// The one file in `dir`.
pub fn only(dir: &Path) -> TestResult<PathBuf> {
    let mut files: Vec<PathBuf> = (std::fs::read_dir(dir)?.flatten())
        .map(|entry| entry.path())
        .collect();
    match (files.pop(), files.is_empty()) {
        (Some(file), true) => Ok(file),
        _ => Err(format!("not one file in {}", dir.display()).into()),
    }
}

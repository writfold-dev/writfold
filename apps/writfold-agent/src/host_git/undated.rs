//! Resuming from a record a released build wrote.
use super::*;
use std::os::unix::ffi::OsStrExt as _;

/// A record that holds 0 for a birth time, as released builds wrote it,
/// still resumes, and is written again with the time.
#[test]
fn a_record_of_a_released_build_still_resumes() -> TestResult {
    let place = place("undated")?;
    plain(&place.tree, &["init", "-q"])?;
    session(&place, &place.tree, false)?;
    let record = place.kb.join(".git/writfold/host-git/s");
    // The record holds every place of the process: only this test's are
    // taken, so no other test's are touched.
    let own = place
        .tree
        .parent()
        .ok_or("no parent")?
        .as_os_str()
        .as_bytes();
    let written = std::fs::read(&record).map_err(text)?;
    let fields: Vec<&[u8]> = written.split(|byte| *byte == 0).collect();
    let mut undated = Vec::new();
    for entry in fields.split(|field| *field == b"\n") {
        let entry: Vec<&[u8]> = entry.iter().copied().skip_while(|f| f.is_empty()).collect();
        if !entry.first().is_some_and(|path| path.starts_with(own)) {
            continue;
        }
        for field in entry.iter().filter(|field| !field.is_empty()) {
            match field.iter().filter(|byte| **byte == b':').count() {
                2 => {
                    let end = field.iter().rposition(|byte| *byte == b':').unwrap_or(0);
                    undated.extend_from_slice(field.get(..end).unwrap_or_default());
                    undated.extend_from_slice(b":0\0");
                }
                _ => undated.extend([*field, &b"\0"[..]].concat()),
            }
        }
        undated.extend_from_slice(b"\n\0");
    }
    assert!(!undated.is_empty());
    std::fs::write(&record, &undated).map_err(text)?;
    session(&place, &place.tree, true)?;
    assert_eq!(host::refused(&place.tree), None);
    let rewritten = std::fs::read(&record).map_err(text)?;
    for field in rewritten.split(|byte| *byte == 0) {
        assert!(!field.ends_with(b":0"), "a birth time was not written");
    }
    Ok(())
}

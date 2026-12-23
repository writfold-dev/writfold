//! The line numbers a `read` shows (#968): a line copied without them is
//! edited, and one pasted with them is refused in words.
use super::*;

const GUTTER_SCRIPT: &str = r#"{"prompt": "Set the default to 6, then 7.",
 "turns": [
  [{"call": {"tool": "read", "kind": "read", "subject": "docs/rust.md"}}],
  [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
  [{"call": {"tool": "edit", "kind": "write", "subject": "src/config.rs", "args": "{\"before\": \"pub const DEFAULT_MS: u64 = 5;\", \"after\": \"pub const DEFAULT_MS: u64 = 6;\"}"}}],
  [{"call": {"tool": "read", "kind": "read", "subject": "src/config.rs"}}],
  [{"call": {"tool": "edit", "kind": "write", "subject": "src/config.rs", "args": "{\"before\": \"1│pub const DEFAULT_MS: u64 = 6;\", \"after\": \"pub const DEFAULT_MS: u64 = 7;\"}"}}],
  [{"call": {"tool": "kb", "kind": "kb", "subject": "find config"}}],
  ["done"]
 ]}"#;

#[test]
fn a_line_is_edited_as_copied_without_its_number_and_refused_with_it() -> TestResult {
    let (_dir, kb, run) = world("gutter")?;
    put(&script_of(&kb), GUTTER_SCRIPT)?;
    let (said, code) = agent(&kb, &run, "s-g")?;
    in_order(
        &said,
        &[
            "edited · L1",
            "`before` has the line numbers `read` shows",
            "next: quote the same lines without the number",
        ],
    );
    assert_eq!(code, 0, "{said}");
    let config = std::fs::read_to_string(kb.join("src/config.rs"))?;
    assert!(
        config.starts_with("pub const DEFAULT_MS: u64 = 6;\n"),
        "{config}"
    );
    Ok(())
}

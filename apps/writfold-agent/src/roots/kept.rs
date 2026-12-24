//! The lists of tool roots the operator has accepted, in their own state.
use std::path::{Path, PathBuf};

/// Where the operator's private state lives: `~/.config/writfold`.
pub(super) fn state_dir(home: &Path) -> PathBuf {
    home.join(".config/writfold")
}

/// Whether the operator has accepted a list with this digest.
pub fn accepted(home: &Path, digest: &str) -> bool {
    std::fs::read_to_string(state_dir(home).join("accepted-tool-roots"))
        .is_ok_and(|text| text.lines().any(|line| line.trim() == digest))
}

/// Record the operator's acceptance of a list.
pub fn accept(home: &Path, digest: &str) -> std::io::Result<()> {
    use std::io::Write;
    let dir = state_dir(home);
    std::fs::create_dir_all(&dir)?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("accepted-tool-roots"))?;
    writeln!(file, "{digest}")
}

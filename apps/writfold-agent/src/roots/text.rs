//! The text of a harness file. These files narrow what a session may do, so
//! one that is there and does not read is never taken as absent. A link that
//! leads nowhere is there.
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// How often a file that changes while it is read is read.
const TRIES: u32 = 5;
const PAUSE: Duration = Duration::from_millis(20);

/// The text of `file`, or none where there is no entry at all. Every other
/// failure is an error that names the file.
pub(crate) fn file_text(file: &Path) -> Result<Option<String>, String> {
    text_by(file, writfold_runtime::fs::read_file_to_string)
}

fn text_by(
    file: &Path,
    mut read: impl FnMut(&Path) -> io::Result<String>,
) -> Result<Option<String>, String> {
    let mut tries = 1;
    loop {
        let why = match read(file) {
            Ok(text) => return Ok(Some(text)),
            Err(why) => why,
        };
        if matches!(why.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) {
            return match leads_nowhere(file) {
                Some((link, target)) => Err(format!(
                    "{}: {} is a link to {}, which is not there",
                    file.display(),
                    link.display(),
                    target.display()
                )),
                None => Ok(None),
            };
        }
        // An editor may be saving it.
        if tries < TRIES && writfold_runtime::fs::changed_while_read(&why) {
            tries += 1;
            std::thread::sleep(PAUSE);
            continue;
        }
        return Err(format!("{}: {why}", file.display()));
    }
}

/// The link on the way to `file` that leads nowhere, and what it holds: the
/// file itself a link to nothing, or a folder of it a link to no folder.
fn leads_nowhere(file: &Path) -> Option<(PathBuf, PathBuf)> {
    file.ancestors().find_map(|at| {
        let target = std::fs::read_link(at).ok()?;
        let leads = std::fs::metadata(at).is_ok_and(|met| at == file || met.is_dir());
        (!leads).then(|| (at.to_path_buf(), target))
    })
}

#[cfg(test)]
mod tests;

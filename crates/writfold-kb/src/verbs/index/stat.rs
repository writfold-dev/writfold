//! What `index status` says of Git's own stored file data.
use crate::emit::Answer;
use crate::error::Result;
use crate::index;
use crate::session::Session;

/// A copied or restored tree, said (#1475), with the one command that ends
/// it where that can be run. It reads no file, on `index status` only.
pub(super) fn stale_stat(session: &Session<'_>, answer: &mut Answer) -> Result<()> {
    let (Some(repo), Some(git)) = (&session.ws.repo, &session.git) else {
        return Ok(());
    };
    match index::stat_data_stale(repo, git) {
        Ok(false) => {}
        Ok(true) => {
            let next = match writfold_runtime::git::stale::writable(repo.reads().git_dir) {
                true => "; next: run `git update-index -q --refresh` once",
                false => "",
            };
            answer.notes.push(format!(
                "git-stat: stale for this tree, as after a copy or a restore: every command here \
                 compares the content of each file{next}"
            ));
        }
        // A note of its own: the rest of the status stands without it.
        Err(why) => (answer.notes).push(format!("git-stat: not looked at: {why}")),
    }
    Ok(())
}

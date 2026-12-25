//! What `index status` says of Git's own stored file data.
use crate::emit::Answer;
use crate::error::Result;
use crate::index;
use crate::session::Session;

/// A copied or restored tree, said with the one command that ends it
/// (#1475). One Git call that reads no file, on `index status` only.
pub(super) fn stale_stat(session: &Session<'_>, answer: &mut Answer) -> Result<()> {
    let (Some(repo), Some(git)) = (&session.ws.repo, &session.git) else {
        return Ok(());
    };
    if index::stat_data_stale(repo, git)? {
        answer.notes.push(
            "git-stat: stale for this tree, as after a copy or a restore: every command here \
             compares the content of each file; next: run `git update-index -q --refresh` once"
                .into(),
        );
    }
    Ok(())
}

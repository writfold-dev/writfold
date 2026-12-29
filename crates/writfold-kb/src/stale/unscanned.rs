//! What `kb stale` does not scan (#217). Its universe is every file Git
//! lists under the KB. A file the index reads as a record has its
//! citations judged; a path the layout leaves out by a declared rule (a
//! dot-path such as `.writfold/`, a run's observations, receipts and
//! evidence, `inventory/cursors/`) is declared out; any other file that
//! holds a citation token (a `.txt`, `.yaml` or `.toml` beside the records)
//! is left over, and the answer is partial while one is. The word comes
//! from the proved `account::whole`; listing and reading the files is
//! tested.
use crate::emit::Answer;
use crate::error::Result;
use crate::layout::classify;
use crate::session::Session;
use writfold_core::account::{self, Member};
use writfold_sources::citations::iter_cite_tokens;

/// The largest file read for a token; a larger one is left over unread.
const MAX_BYTES: u64 = 4 << 20;

/// A path out of the index's universe by a declared layout rule.
fn declared_out(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    if parts.iter().any(|p| p.starts_with('.')) {
        return true;
    }
    if let Some(rp) = crate::layout::split_run_path(path)
        && matches!(
            rp.rest.split('/').next(),
            Some("observations" | "receipts" | "evidence")
        )
    {
        return true;
    }
    matches!(parts.as_slice(), ["inventory", "cursors", ..])
}

/// Whether the file at `path` holds a citation token, or cannot be told
/// (too large or unreadable): either way it is left over.
fn holds_token(session: &Session<'_>, path: &str) -> bool {
    let file = session.ws.root.join(path);
    if std::fs::metadata(&file).map_or(true, |m| m.len() > MAX_BYTES) {
        return true;
    }
    crate::files::bytes(&file).map_or(true, |bytes| {
        iter_cite_tokens(&String::from_utf8_lossy(&bytes))
            .next()
            .is_some()
    })
}

/// The files under `prefix` that hold citation tokens `kb stale` does not
/// scan, and whether its universe is whole without them. Empty outside Git.
fn files(session: &Session<'_>, prefix: &str) -> Result<(Vec<String>, bool)> {
    let (Some(repo), Some(git)) = (&session.ws.repo, &session.git) else {
        return Ok((Vec::new(), true));
    };
    let left: Vec<String> = crate::index::listed_all(repo, git)?
        .into_iter()
        .filter(|p| p.starts_with(prefix))
        .filter(|p| classify(p).is_none() && !declared_out(p))
        .filter(|p| holds_token(session, p))
        .collect();
    let members: Vec<Member> = left.iter().map(|_| Member::Remainder).collect();
    Ok((left, account::whole(&members)))
}

/// Count the files under `prefix` that hold tokens and are not records,
/// name the first, and make the answer partial while there is one.
pub(crate) fn report(session: &Session<'_>, prefix: &str, answer: &mut Answer) -> Result<()> {
    let (files, whole) = files(session, prefix)?;
    if whole {
        return Ok(());
    }
    answer.partial = true;
    answer.counts.push(("unscanned", files.len()));
    let first: Vec<&str> = files.iter().take(3).map(String::as_str).collect();
    answer.notes.push(format!(
        "{} files hold citation tokens kb stale does not scan (not a KB record kind): {}; move them into a record, or out of the KB",
        files.len(),
        first.join(", ")
    ));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::declared_out;

    #[test]
    fn layout_rules_declare_paths_out() {
        assert!(declared_out(".writfold/gates/unit.toml"));
        assert!(declared_out("runs/r1/receipts/a.json"));
        assert!(declared_out("inventory/cursors/x.txt"));
        assert!(!declared_out("notes/plan.txt"));
        assert!(!declared_out("runs/r1/notes.txt"));
    }
}

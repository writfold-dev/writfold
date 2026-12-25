//! `index status|rebuild|verify`: what the index holds, every unreadable
//! file, and whether the index equals a rebuild.
use crate::emit::{Answer, More, Row};
use crate::error::Result;
use crate::index::{
    self, build,
    schema::{TRI_AT, TRI_EQUAL, TRI_SINCE},
    verify::{self, VerifyReport, derived},
};
use crate::session::Session;
use crate::tmpdir::Tmp;
use counts::counted;
use moved::{moved, unsettled};
use rusqlite::{Connection, OptionalExtension};
use std::path::Path;

pub fn status(session: &Session<'_>) -> Result<Answer> {
    let mut answer = Answer::default();
    let location = session.file.as_ref().map_or_else(
        || "in memory (KB not under Git)".to_owned(),
        |f| f.display().to_string(),
    );
    let mut head = Row {
        kind: "index",
        id: session.pin.label(),
        status: Some(session.index.label().to_owned()),
        text: location,
        ..Row::default()
    };
    let mut statement = session
        .conn
        .prepare("SELECT kind, COUNT(*) FROM records GROUP BY kind ORDER BY kind")?;
    let kinds = statement
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, usize>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (kind, count) in kinds {
        head.more.push(More {
            label: "records",
            text: format!("{kind}={count}"),
            ..More::default()
        });
    }
    counts(session, &mut head)?;
    last_refresh(session, &mut head)?;
    others(session, &mut head);
    taken_from(session, &mut head)?;
    answer.rows.push(head);
    let mut statement = session.conn.prepare(
        "SELECT f.path, f.kind, coalesce(f.parse_error, 'duplicate id ' || d.id, '') FROM files f \
         LEFT JOIN dups d ON d.path = f.path WHERE f.parse_status <> 'ok' OR d.path IS NOT NULL ORDER BY f.path",
    )?;
    let unreadable = statement
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (path, kind, reason) in unreadable {
        answer.rows.push(Row {
            kind: "unreadable",
            id: kind,
            text: reason,
            path: Some(path),
            line: None,
            flags: vec!["unreadable".into()],
            ..Row::default()
        });
    }
    runs_not_indexed(session, &mut answer)?;
    ignored(session, &mut answer)?;
    stale_stat(session, &mut answer)?;
    Ok(answer)
}

/// A copied or restored tree, said with the one command that ends it
/// (#1475). One Git call that reads no file, on `index status` only.
fn stale_stat(session: &Session<'_>, answer: &mut Answer) -> Result<()> {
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

/// The KB input files Git ignores (#218), counted and said to be declared
/// out by `.gitignore`: the index's universe is what Git lists, so they are
/// out of it by the KB's own committed text, never a silent remainder. One
/// Git call, on `index status` only.
fn ignored(session: &Session<'_>, answer: &mut Answer) -> Result<()> {
    let (Some(repo), Some(git)) = (&session.ws.repo, &session.git) else {
        return Ok(());
    };
    let ignored = index::ignored(repo, git)?;
    answer.counts.push(("ignored", ignored.len()));
    if !ignored.is_empty() {
        let first: Vec<&str> = ignored.iter().take(3).map(String::as_str).collect();
        let more = ignored.len().saturating_sub(first.len());
        answer.notes.push(format!(
            "ignored: {}, declared out by .gitignore (not indexed, not counted): {}{}",
            ignored.len(),
            first.join(", "),
            if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            }
        ));
    }
    Ok(())
}

/// Run directories without `manifest.json`, and manifests outside
/// `runs/<id>/` (#98): named, as `kb runs` cannot list them.
fn runs_not_indexed(session: &Session<'_>, answer: &mut Answer) -> Result<()> {
    let bare = crate::index::query::runs_without_manifest(&session.conn)?;
    if !bare.is_empty() {
        answer.counts.push(("no_manifest", bare.len()));
    }
    for dir in bare {
        answer.rows.push(Row {
            kind: "unreadable",
            id: "run".into(),
            text: "no manifest.json: a run directory kb runs cannot list".into(),
            path: Some(dir),
            flags: vec!["no-manifest".into()],
            ..Row::default()
        });
    }
    for path in crate::index::query::stray_manifests(&session.conn)? {
        answer.rows.push(Row {
            kind: "not-a-run",
            id: "doc".into(),
            text: "only runs/<id>/manifest.json is a run".into(),
            path: Some(path),
            flags: vec!["not-a-run".into()],
            ..Row::default()
        });
    }
    Ok(())
}

/// The `count:` lines of `index status`.
fn counts(session: &Session<'_>, head: &mut Row) -> Result<()> {
    for (label, count) in counted(&session.conn)? {
        head.more.push(More {
            label: "count",
            text: format!("{label}={count}"),
            ..More::default()
        });
    }
    Ok(())
}

/// The graph work of the last in-place refresh (#59), when there was one
/// since the last rebuild.
fn last_refresh(session: &Session<'_>, head: &mut Row) -> Result<()> {
    let last: Option<String> = session
        .conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'last_refresh'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(text) = last {
        head.more.push(More {
            label: "last-refresh",
            text,
            ..More::default()
        });
    }
    Ok(())
}

/// The other index files of this KB root: another version's (each schema
/// and extractor keeps its own), or one a killed process left. They cost
/// disk and nothing else; a rebuild removes what nothing has written for
/// seven days.
fn others(session: &Session<'_>, head: &mut Row) {
    let Some(place) = (session.ws.repo.as_ref()).and_then(|r| index::place::Place::of(r).ok())
    else {
        return;
    };
    for other in place.others() {
        head.more.push(More {
            label: "other-index",
            text: format!(
                "{} ({} KiB, last written {} h ago)",
                other.name,
                other.bytes / 1024,
                other.idle / 3600
            ),
            ..More::default()
        });
    }
}

/// The sibling work tree this index was taken from, if it was (#1357).
fn taken_from(session: &Session<'_>, head: &mut Row) -> Result<()> {
    if let Some(tree) = index::takeover::taken_from(&session.conn)? {
        head.more.push(More {
            label: "taken-from",
            text: tree.display().to_string(),
            ..More::default()
        });
    }
    Ok(())
}

/// Rebuild the same snapshot and compare it with the index, table by
/// table; a difference replaces the index with the rebuild and fails.
pub fn verify(session: &Session<'_>, hooks: (&dyn Fn(), &dyn Fn())) -> Result<Answer> {
    let report = match (&session.ws.repo, &session.git, &session.file) {
        (Some(repo), Some(git), Some(file)) => {
            let snapshot = index::observe(session.ws, repo, git)?;
            verify::against_rebuild(session.ws, repo, git, (file, None), &snapshot, hooks)?
        }
        _ => outside_git(session)?,
    };
    Ok(render(&report))
}

/// A KB outside Git: rebuild into a temporary file (never into memory, so
/// a large KB needs disk, not RAM) and compare; nothing is replaced, since
/// such an index is rebuilt on every read anyway.
fn outside_git(session: &Session<'_>) -> Result<VerifyReport> {
    outside_git_in(&std::env::temp_dir(), &session.ws.root, &session.conn)
}

/// [`outside_git`] with the scratch directory under `base`. The directory
/// has a name of its own per call and goes when its guard drops, on
/// success, on an error and on a panic alike.
fn outside_git_in(base: &Path, root: &Path, current: &Connection) -> Result<VerifyReport> {
    let dir = Tmp::create_in(base, "verify")?;
    let mut rebuilt = Connection::open(dir.path().join("rebuild.sqlite"))?;
    rebuilt.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;")?;
    build::build(
        &mut rebuilt,
        index::inputs(root, index::walk(root)?),
        &[],
        true,
    )?;
    verify::compare(current, &rebuilt)
}

/// Compare the index with a derivation of every file, the full-text
/// indexes left unbuilt: what `kb check` runs. It repairs nothing.
pub fn check(session: &Session<'_>, meanwhile: &dyn Fn()) -> Result<Answer> {
    let report = match (&session.ws.repo, &session.git, &session.file) {
        (Some(repo), Some(git), Some(file)) => {
            let snapshot = index::observe(session.ws, repo, git)?;
            derived::against_files(session.ws, repo, git, file, &snapshot, meanwhile)?
        }
        _ => {
            let dir = Tmp::create_in(&std::env::temp_dir(), "check")?;
            let files = index::inputs(&session.ws.root, index::walk(&session.ws.root)?);
            derived::compare(&session.conn, files, &[], &dir.path().join("derived"))?
        }
    };
    let mut answer = tables(&report, "derived");
    let mut skipped = Row {
        kind: "check",
        id: "trigram-index".into(),
        status: Some("skipped".into()),
        text: unchecked_trigram(&session.conn)?,
        ..Row::default()
    };
    skipped.more.push(More {
        label: "next",
        text: "writfold kb index verify".into(),
        ..More::default()
    });
    answer.rows.push(skipped);
    if moved(report.moved, &mut answer) {
        return Ok(answer);
    }
    if let Some(difference) = report.first_difference() {
        answer.failed = true;
        answer.notes.push(format!(
            "the index differs from a derivation of the files at {difference}; nothing was replaced, next: writfold kb index verify"
        ));
    }
    Ok(answer)
}

/// What is said of the trigram entries where they are not compared.
pub fn unchecked_trigram(index: &Connection) -> Result<String> {
    let mut text =
        "its entries are compared, and substring probes run, by index verify only".to_owned();
    if let Some(equal) = verify::note(index, TRI_EQUAL)? {
        let counted = verify::note(index, TRI_AT)? == verify::note(index, "pin")?;
        let since = match verify::note(index, TRI_SINCE)? {
            Some(files) if counted => format!("{files} files re-derived since"),
            _ => "files re-derived since are not counted (an older version refreshed this index)"
                .to_owned(),
        };
        text = format!("{text}; last equal to a rebuild at kb={equal}, {since}");
    }
    Ok(text)
}

/// The table rows and the `fts` check, with the other side named `other`.
fn tables(report: &VerifyReport, other: &'static str) -> Answer {
    let mut answer = Answer::default();
    for table in &report.tables {
        let equal = table.difference.is_none() && table.digest == table.rebuilt_digest;
        let mut row = Row {
            kind: "table",
            id: table.name.to_owned(),
            status: Some(if equal { "equal" } else { "differs" }.to_owned()),
            text: format!("rows={} sha256={}", table.rows, &table.digest[..12]),
            ..Row::default()
        };
        if let Some(key) = &table.difference {
            row.more.push(More {
                label: "first-difference",
                text: key.clone(),
                ..More::default()
            });
            row.more.push(More {
                label: other,
                text: format!("sha256={}", &table.rebuilt_digest[..12]),
                ..More::default()
            });
        }
        answer.rows.push(row);
    }
    let integrity = Row {
        kind: "check",
        id: "fts-integrity".into(),
        status: Some(
            if report.integrity.is_none() {
                "ok"
            } else {
                "failed"
            }
            .to_owned(),
        ),
        text: report.integrity.clone().unwrap_or_default(),
        ..Row::default()
    };
    answer.rows.push(integrity);
    answer
}

fn render(report: &VerifyReport) -> Answer {
    let mut answer = tables(report, "rebuilt");
    answer.rows.push(trigram(&report.trigram));
    answer.rows.push(probes(&report.probes));
    if moved(report.moved, &mut answer) {
        unsettled(&mut answer);
        return answer;
    }
    if let Some(difference) = report.first_difference() {
        answer.failed = true;
        answer.notes.push(match report.replaced {
            true => format!(
                "the index differed from a rebuild at {difference}; the rebuild replaced it"
            ),
            false => format!("the index differs from a rebuild at {difference}"),
        });
    }
    answer
}

/// The row of the trigram index's comparison.
fn trigram(found: &verify::fulltext::Trigram) -> Row {
    let status = match found.difference {
        None => "equal",
        Some(_) => "differs",
    };
    let text = format!("documents={} entries={}", found.documents, found.entries);
    checked("trigram-index", status, text, found.difference.as_ref())
}

/// The row of the substring probes.
fn probes(found: &verify::probes::Probes) -> Row {
    let status = match found.difference {
        None => "equal",
        Some(_) => "differs",
    };
    let text = format!("texts={}", found.asked);
    checked("substring-probes", status, text, found.difference.as_ref())
}

fn checked(id: &str, status: &str, text: String, difference: Option<&String>) -> Row {
    let mut row = Row {
        kind: "check",
        id: id.into(),
        status: Some(status.to_owned()),
        text,
        ..Row::default()
    };
    if let Some(difference) = difference {
        row.more.push(More {
            label: "first-difference",
            text: difference.clone(),
            ..More::default()
        });
    }
    row
}

/// `index verify` with `meanwhile` run once the live index is copied and
/// `after_build` once the copy is compared with the rebuild: tests
/// interleave a second writer there (#58). The verb runs nothing there.
pub fn index_verify_with(
    request: &crate::Request,
    meanwhile: &dyn Fn(),
    after_build: &dyn Fn(),
) -> Result<crate::emit::Output> {
    let ws = crate::workspace::discover(request.kb.as_deref(), &request.cwd)?;
    let now = request.now.unwrap_or_else(crate::time::now);
    let tool = match &ws.repo {
        Some(_) => Some(crate::workspace::GitTool::locate()?),
        None => None,
    };
    let session = crate::session::Session::open(&ws, tool.as_ref(), false, now)?;
    let answer = verify(&session, (meanwhile, after_build))?;
    framed(&session, request, "index-verify", &answer)
}

/// [`index_verify_with`] for `index check`: `meanwhile` runs once the
/// live index is copied and before the KB is observed again.
pub fn index_check_with(
    request: &crate::Request,
    meanwhile: &dyn Fn(),
) -> Result<crate::emit::Output> {
    let ws = crate::workspace::discover(request.kb.as_deref(), &request.cwd)?;
    let now = request.now.unwrap_or_else(crate::time::now);
    let tool = match &ws.repo {
        Some(_) => Some(crate::workspace::GitTool::locate()?),
        None => None,
    };
    let session = crate::session::Session::open(&ws, tool.as_ref(), false, now)?;
    let answer = check(&session, meanwhile)?;
    framed(&session, request, "index-check", &answer)
}

fn framed(
    session: &Session<'_>,
    request: &crate::Request,
    verb: &str,
    answer: &Answer,
) -> Result<crate::emit::Output> {
    let frame = crate::emit::Frame {
        verb: verb.into(),
        args: Vec::new(),
        budget: request.budget,
        cursor: request.cursor.clone(),
        json: request.json,
    };
    session.emit(answer, &frame)
}

#[cfg(test)]
mod count_tests;
mod counts;
mod moved;
#[cfg(test)]
mod outside_tests;

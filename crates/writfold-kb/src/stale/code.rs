//! Code and gate citations. Repositories are read side by side, at most
//! [`super::checker::at_once`] at a time, and their results taken in
//! repository order. A full clone whose citations all sit on the target takes
//! two Git processes: one `--batch-check` for the commits and cited paths
//! ([`super::ahead`]), and one `--batch` for the files whose blob differs;
//! verdicts that claim a change add one `rev-list` for how the cited commits
//! relate to the target. A missing path adds one tree listing (an exact
//! rename by blob), and a rename with edits one `diff-tree` per cited commit
//! ([`rename`]). A partial clone's code citations are decided by blob id
//! (`partial`): its blobs may need a fetch. A Git failure in one repository
//! makes that repository's citations unverifiable (`git-error: …`), not the
//! run fail. Measured over 90 such repositories: 273 processes for one
//! `kb stale`, three of them the KB's own; 867 before (#1212).
use super::ahead::{Ahead, peeled};
use super::failed::per_repo_or;
use super::side::{self, Turn};
use super::span::{Located, locate};
use super::target::{self as resolver, Asked as Ask};
use super::{Checked, Cite, Verdict, behind, checker, pin_receipt, pinned, rename, repos};
use crate::error::Result;
use crate::session::Session;
use crate::workspace::{CANCELLED, budgets};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use writfold_core::verdict::{Verdict as Kernel, other_blob};
use writfold_domain::GitObjectId;
use writfold_runtime::git::{GitExecutable, pinned_blobs, resolved_tree};

pub fn check(
    session: &Session<'_>,
    cites: &[Cite],
    indices: &[usize],
) -> Result<Vec<(usize, Checked)>> {
    let way = Way {
        together: true,
        at_once: checker::at_once(),
    };
    check_in(session, cites, indices, way)
}

/// How the questions are asked. The verdicts do not depend on it.
#[derive(Clone, Copy)]
struct Way {
    together: bool,
    at_once: usize,
}

/// One repository to read: everything the KB says about it, taken before
/// the Git processes start.
struct Job<'a> {
    repo: String,
    dir: PathBuf,
    members: Vec<usize>,
    url: Option<String>,
    named: bool,
    pin: Option<String>,
    declared: Option<&'a crate::declared::Declared>,
    pinned: Option<(String, Vec<usize>)>,
}

/// One repository's verdicts as Git gave them: the pinned citations of an
/// attached store, the rest, and a partial clone's code citations.
struct Read {
    pinned: Option<Verdicts>,
    others: Verdicts,
    code: Option<Verdicts>,
}

type Verdicts = Result<Vec<(usize, Checked)>>;

fn check_in(
    session: &Session<'_>,
    cites: &[Cite],
    indices: &[usize],
    way: Way,
) -> Result<Vec<(usize, Checked)>> {
    let mut out = Vec::new();
    let groups = by_repo(cites, indices, &mut out);
    let Some(git) = session.git.as_ref() else {
        out.extend(
            groups
                .into_values()
                .flatten()
                .map(|i| (i, missing("no git executable"))),
        );
        return Ok(out);
    };
    let stores = crate::store::read(&session.ws.root)?;
    let declared = crate::declared::read(&session.ws.root)?;
    let mut jobs = Vec::new();
    // What an attached store answers without Git, in its place in the order.
    let mut before: Vec<(usize, Vec<(usize, Checked)>)> = Vec::new();
    for (repo, members) in groups {
        let (dir, members, url, named, pinned) = match stores.get(&repo) {
            Some(store) => match pinned::split(session, store, cites, members) {
                pinned::Split::Answered(found) => {
                    let found = stand_in(session, store, cites, found);
                    before.push((jobs.len(), found));
                    continue;
                }
                pinned::Split::Read { dir, head, pinned } => {
                    let read = Some((repo.clone(), pinned));
                    (dir, head, Some(store.url.clone()), true, read)
                }
            },
            None => {
                let url = members.iter().find_map(|&i| cites[i].field("url"));
                let Some((dir, via)) = repos::resolve_via(Some(session.ws), &repo, url.as_deref())
                else {
                    let found = members.iter().map(|&i| (i, missing("repo-not-local")));
                    before.push((jobs.len(), found.collect()));
                    continue;
                };
                let named = matches!(via, repos::Via::Map | repos::Via::Path);
                (dir, members, url, named, None)
            }
        };
        jobs.push(Job {
            pin: repos::mapped_ref(Some(session.ws), &repo),
            declared: crate::declared::find(&declared, &repo),
            repo,
            dir,
            members,
            url,
            named,
            pinned,
        });
    }
    let found = side::run(&jobs, way.at_once, rename::REV_CAP, |job, turn| {
        let ask = Ask {
            repo: &job.repo,
            url: job.url.as_deref(),
            pin: job.pin.as_deref(),
            named: job.named,
            declared: job.declared,
        };
        read_repo(git, job, &ask, cites, way, turn)
    });
    let mut before = before.into_iter().peekable();
    for (at, (job, read)) in jobs.iter().zip(found).enumerate() {
        while let Some((_, found)) = before.next_if(|(n, _)| *n <= at) {
            out.extend(found);
        }
        if let (Some((store, members)), Some(found)) = (&job.pinned, read.pinned)
            && let Some(store) = stores.get(store)
        {
            out.extend(stand_in(
                session,
                store,
                cites,
                per_repo_or(found, members)?,
            ));
        }
        let (code, members) = split(&job.dir, cites, &job.members);
        out.extend(per_repo_or(read.others, &members)?);
        if let Some(found) = read.code {
            out.extend(per_repo_or(found, &code)?);
        }
    }
    out.extend(before.flat_map(|(_, found)| found));
    Ok(out)
}

/// A pinned citation this machine cannot judge may read a recorded verdict
/// instead (#4).
fn stand_in(
    session: &Session<'_>,
    store: &crate::store::Store,
    cites: &[Cite],
    found: Vec<(usize, Checked)>,
) -> Vec<(usize, Checked)> {
    let root = &session.ws.root;
    found
        .into_iter()
        .map(|(i, c)| {
            let stood = pin_receipt::stand_in(root, store, &cites[i], c, session.now);
            (i, stood)
        })
        .collect()
}

/// A partial clone's code citations, which are decided by blob id (#182),
/// and the rest.
fn split(dir: &Path, cites: &[Cite], members: &[usize]) -> (Vec<usize>, Vec<usize>) {
    let (gates, members): (Vec<usize>, Vec<usize>) = members
        .iter()
        .partition(|&&i| cites[i].kind.as_deref() == Some("gate"));
    match repos::partial(dir) {
        true => (members, gates),
        false => (Vec::new(), [gates, members].concat()),
    }
}

/// The Git processes of one repository.
fn read_repo(
    git: &GitExecutable<'_>,
    job: &Job<'_>,
    ask: &Ask<'_>,
    cites: &[Cite],
    way: Way,
    turn: &Turn<'_>,
) -> Read {
    let pinned = (job.pinned.as_ref())
        .map(|(_, members)| pinned::check(git, &job.dir, cites, members, way.together));
    let (code, members) = split(&job.dir, cites, &job.members);
    let mut ahead = match way.together {
        true => ahead(git, job, ask, cites),
        false => Ahead::none(false),
    };
    let others = check_repo(git, (&job.dir, ask), cites, &members, &mut ahead, turn);
    let code = (!code.is_empty())
        .then(|| super::partial::resolved((git, &ahead), (&job.dir, ask), cites, &code));
    Read {
        pinned,
        others,
        code,
    }
}

/// What can be asked before the target is known: every commit that may be
/// the target, the cited commits, and, in a full clone, what each cited path
/// holds at each. A partial clone is asked about commits only: one blob it
/// lacks would fail the whole batch.
fn ahead(git: &GitExecutable<'_>, job: &Job<'_>, ask: &Ask<'_>, cites: &[Cite]) -> Ahead {
    let specs = resolver::candidates(&job.dir, ask);
    let mut names: Vec<String> = specs.iter().map(|s| peeled(s)).collect();
    let cited = job.members.iter().map(|&i| &cites[i]);
    names.extend(cited.clone().filter_map(behind::cited_rev).map(peeled));
    if !repos::partial(&job.dir) {
        for cite in cited.filter(|c| c.kind.as_deref() != Some("gate")) {
            let Some(path) = cite.cpath.as_deref().filter(|p| valid_path(p)) else {
                continue;
            };
            names.extend(specs.iter().map(|spec| format!("{spec}:{path}")));
            if let Some(rev) = cite.rev.as_deref().filter(|_| cite.blob.is_none()) {
                names.push(format!("{rev}:{path}"));
            }
        }
        names.push("0".repeat(40));
    }
    Ahead::ask(git, &job.dir, names)
}

/// The citations grouped by the repository they name (a gate citation by
/// its `rev=<repo>@…`); one without a repository is unverifiable in `out`.
fn by_repo(
    cites: &[Cite],
    indices: &[usize],
    out: &mut Vec<(usize, Checked)>,
) -> BTreeMap<String, Vec<usize>> {
    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for &index in indices {
        let cite = &cites[index];
        let repo = match cite.kind.as_deref() {
            Some("gate") => cite
                .rev
                .as_deref()
                .and_then(|r| r.split_once('@'))
                .map(|(repo, _)| repo.to_owned()),
            _ => cite.repo.clone(),
        };
        match repo {
            Some(repo) => groups.entry(repo).or_default().push(index),
            None => out.push((index, missing("missing repo="))),
        }
    }
    groups
}

/// Why a blob the tree names cannot be read (#577).
const UNREADABLE: &str =
    "git-error: the blob at the cited path could not be read (is its promisor remote reachable?)";

pub(super) fn missing(reason: &str) -> Checked {
    Checked {
        verdict: Verdict::Unverifiable(reason.into()),
        head: "none".into(),
        recorded: None,
    }
}

pub(crate) fn valid_path(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\n')
        && !path.split('/').any(|part| part == "..")
}

fn check_repo(
    git: &GitExecutable<'_>,
    (dir, ask): (&Path, &Ask<'_>),
    cites: &[Cite],
    members: &[usize],
    ahead: &mut Ahead,
    turn: &Turn<'_>,
) -> Result<Vec<(usize, Checked)>> {
    let resolved = resolver::resolve_with(git, dir, ask, ahead)?;
    let Some(target) = resolved.commit.clone() else {
        let why = resolved
            .why
            .as_deref()
            .unwrap_or("repository has no commit");
        return Ok(members.iter().map(|&i| (i, missing(why))).collect());
    };
    let paths: Vec<&str> = (members.iter())
        .filter_map(|&i| cites[i].cpath.as_deref().filter(|p| valid_path(p)))
        .collect();
    ahead.alias(&target, &resolver::candidates(dir, ask), &paths);
    let named = &resolved.rule;
    let head = format!("{}:{named}", target.as_str());
    let mut out = Vec::new();
    let mut names = Vec::new();
    let mut asked = Vec::new();
    for &index in members {
        let cite = &cites[index];
        if cite.kind.as_deref() == Some("gate") {
            let sha = cite
                .rev
                .as_deref()
                .and_then(|r| r.split_once('@'))
                .map(|(_, s)| s.to_lowercase());
            let fresh = sha.is_some_and(|s| s.len() >= 7 && target.as_str().starts_with(&s));
            let verdict = if fresh {
                Verdict::Fresh
            } else {
                Verdict::Changed { detail: None }
            };
            out.push((
                index,
                Checked {
                    verdict,
                    head: head.clone(),
                    recorded: None,
                },
            ));
            continue;
        }
        let Some(path) = cite.cpath.as_deref().filter(|p| valid_path(p)) else {
            out.push((index, missing("missing or invalid path=")));
            continue;
        };
        names.push(format!("{}:{path}", target.as_str()));
        let pinned = cite.rev.as_deref().filter(|_| cite.blob.is_none());
        names.push(pinned.map_or_else(|| "0".repeat(40), |rev| format!("{rev}:{path}")));
        // Whether this clone holds the cited commit at all (#90).
        names.push(pinned.map_or_else(|| "0".repeat(40), |rev| format!("{rev}^{{commit}}")));
        asked.push(index);
    }
    let answers = ahead.check(git, dir, &names)?;
    let asked = Asked {
        indices: &asked,
        answers: &answers,
    };
    let clone = rename::Repo {
        dir,
        shallow: repos::shallow(dir),
    };
    let verdicts = settle(git, clone, &target, cites, asked, turn)?;
    out.extend(verdicts.into_iter().map(|(i, verdict)| {
        (
            i,
            Checked {
                verdict,
                head: head.clone(),
                recorded: None,
            },
        )
    }));
    behind::behind((git, ahead), dir, &resolved, cites, out)
}

type Answer = Option<(GitObjectId, String)>;

/// The citations asked about, with three batch-check answers each: the
/// path at the target, the path at the cited rev, the cited commit.
#[derive(Clone, Copy)]
struct Asked<'a> {
    indices: &'a [usize],
    answers: &'a [Answer],
}

/// Decide each asked citation from the blob answers, reading contents and
/// the tree only where needed.
fn settle(
    git: &GitExecutable<'_>,
    clone: rename::Repo<'_>,
    target: &GitObjectId,
    cites: &[Cite],
    asked: Asked<'_>,
    turn: &Turn<'_>,
) -> Result<Vec<(usize, Verdict)>> {
    let answers = asked.answers;
    let dir = clone.dir;
    let mut decided = Vec::new();
    let mut read: Vec<(usize, GitObjectId, Option<String>)> = Vec::new();
    let mut absent = Vec::new();
    for (n, &index) in asked.indices.iter().enumerate() {
        let cite = &cites[index];
        let now = answers
            .get(3 * n)
            .cloned()
            .flatten()
            .filter(|(_, kind)| kind == "blob");
        let then = answers
            .get(3 * n + 1)
            .cloned()
            .flatten()
            .map(|(id, _)| id.as_str().to_owned());
        let cited = cite.blob.clone().or(then);
        let rev_here = answers.get(3 * n + 2).is_some_and(Option::is_some);
        match now {
            Some((id, _)) if cited.as_deref() == Some(id.as_str()) => {
                decided.push((index, Verdict::Fresh))
            }
            Some((id, _)) if cited.is_some() => read.push((index, id, None)),
            Some((id, _)) => read.push((index, id, Some(unknown(cite, rev_here, clone.shallow)))),
            None => absent.push(index),
        }
    }
    let ids: Vec<GitObjectId> = read.iter().map(|(_, id, _)| id.clone()).collect();
    let contents = if ids.is_empty() {
        Vec::new()
    } else {
        pinned_blobs(git, dir, &ids, budgets()?, &CANCELLED)?
    };
    for ((index, _, unknown), bytes) in read.iter().zip(contents) {
        let text = String::from_utf8_lossy(&bytes);
        decided.push((*index, by_span(&cites[*index], &text, unknown.as_deref())));
    }
    if !absent.is_empty() {
        let tree = resolved_tree(git, dir, target, budgets()?, &CANCELLED)?;
        let mut edited = Vec::new();
        for index in absent {
            let cite = &cites[index];
            // The tree names a blob at the cited path that Git cannot read
            // (its promisor remote is out of reach): the source cannot be
            // read, which is never a move (#577).
            if cite
                .cpath
                .as_deref()
                .is_some_and(|path| tree.iter().any(|entry| entry.path == path))
            {
                decided.push((index, Verdict::Unverifiable(UNREADABLE.into())));
                continue;
            }
            let renamed = cite
                .blob
                .as_deref()
                .and_then(|blob| tree.iter().find(|entry| entry.blob.as_str() == blob));
            match renamed {
                Some(entry) => decided.push((
                    index,
                    Verdict::Moved {
                        path: Some(entry.path.clone()),
                        first: cite.first.unwrap_or(1),
                        last: cite.last.unwrap_or(1),
                    },
                )),
                None => edited.push(index),
            }
        }
        if !edited.is_empty() {
            let followed = rename::follow(git, clone, target, &tree, cites, &edited, turn)?;
            decided.extend(followed);
        }
    }
    Ok(decided)
}

/// Why no cited blob is known for a citation whose path holds another blob.
fn unknown(cite: &Cite, rev_here: bool, shallow: bool) -> String {
    match &cite.rev {
        Some(_) if !rev_here => rename::history(shallow),
        Some(_) => {
            "nothing-to-compare: the path is not at the cited rev, and there is no blob=".into()
        }
        None => "nothing-to-compare: no blob= or rev= to compare with".into(),
    }
}

/// Another blob at the cited path, decided by the kernel's [`other_blob`]
/// (#90): `unknown` is why no cited blob is known, `None` when one was
/// compared and differs.
fn by_span(cite: &Cite, text: &str, unknown: Option<&str>) -> Verdict {
    let located = match (&cite.span, cite.first, cite.last) {
        (Some(span), Some(first), Some(last)) => Some(locate(text, first, last, span)),
        _ => None,
    };
    let (first, last) = (cite.first.unwrap_or(1), cite.last.unwrap_or(1));
    match other_blob(unknown.is_none(), located) {
        Kernel::Fresh => Verdict::Fresh,
        Kernel::Moved => {
            let (first, last) = match located {
                Some(Located::At(a, b)) => (a, b),
                _ => (first, last),
            };
            Verdict::Moved {
                path: None,
                first,
                last,
            }
        }
        Kernel::Unverifiable => Verdict::Unverifiable(unknown.unwrap_or_default().to_owned()),
        _ if located.is_none() => Verdict::Changed {
            detail: Some("blob differs; no span digest to search".into()),
        },
        _ if located == Some(Located::Unsearched) => Verdict::Changed {
            detail: Some("unsearched: file too long".into()),
        },
        _ => {
            let symbol = cite.field("sym").and_then(|sym| {
                let short = sym
                    .rsplit("::")
                    .next()
                    .unwrap_or(&sym)
                    .rsplit('.')
                    .next()
                    .unwrap_or(&sym)
                    .to_owned();
                text.lines()
                    .position(|line| line.contains(&short))
                    .map(|n| format!("sym {sym} at line {}", n + 1))
            });
            Verdict::Changed { detail: symbol }
        }
    }
}

#[cfg(test)]
#[path = "ways_tests.rs"]
mod ways;

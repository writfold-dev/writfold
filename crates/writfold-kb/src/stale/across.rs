//! The repositories of one `stale`, read side by side (#1212): what the KB
//! says about each is taken first, on this thread; the Git processes run in
//! [`side`]; and the verdicts are put together in repository order.
use super::ahead::{Ahead, peeled};
use super::code::{by_repo, check_repo, missing, valid_path};
use super::failed::per_repo_or;
use super::side::{self, Turn};
use super::target::{self as resolver, Asked as Ask};
use super::{Checked, Cite, behind, pin_receipt, pinned, rename, repos};
use crate::declared::Declared;
use crate::error::Result;
use crate::session::Session;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use writfold_runtime::git::GitExecutable;

/// How the questions are asked. The verdicts do not depend on it.
#[derive(Clone, Copy)]
pub(super) struct Way {
    pub(super) together: bool,
    pub(super) at_once: usize,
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

/// The repositories to read, and what an attached store answers without
/// Git, each with the number of jobs before it.
type Jobs<'a> = (Vec<Job<'a>>, Vec<(usize, Vec<(usize, Checked)>)>);

fn jobs<'a>(
    session: &Session<'_>,
    cites: &[Cite],
    groups: BTreeMap<String, Vec<usize>>,
    (stores, declared): (&crate::store::Stores, &'a [Declared]),
) -> Result<Jobs<'a>> {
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
            declared: crate::declared::find(declared, &repo),
            repo,
            dir,
            members,
            url,
            named,
            pinned,
        });
    }
    Ok((jobs, before))
}

pub(super) fn check_in(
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
    let (jobs, before) = jobs(session, cites, groups, (&stores, &declared))?;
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

#[cfg(test)]
#[path = "ways_tests.rs"]
mod ways;

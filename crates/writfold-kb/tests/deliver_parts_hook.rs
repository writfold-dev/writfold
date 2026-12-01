//! The guard hook on a bundled route (#188): `gh pr create` passes only when
//! each part the route names carries that part of a checked candidate.
#[path = "delivery_round/helpers.rs"]
mod helpers;
mod support;

use helpers::{CLEAN, RUN, check, deliver, file, guard, ids, show};
use std::path::PathBuf;
use support::{NOW, TestResult, World};
use writfold_kb::deliver::DeliverVerb;
use writfold_kb::deliver::candidate::Prepare;

const PR: &str =
    "schema = \"writfold-delivery-mode/1\"\nmode = \"pr\"\nchecks = [\"paragraphs.bounded\"]\n";
const GUARD: &str = "schema = \"writfold-guard/1\"\ncommands = []\ntools = []\nroutes = [\"gh pr create: mode=pr part.title=--title,-t part.body=--body,-b part.body.file=--body-file,-F\"]\n";
const TITLE: &str = "Batch the ledger writes";

fn bundle(w: &World, at: i64) -> TestResult<String> {
    let before = ids(w);
    let parts = vec![
        ("title".into(), file(w, "title.md", &format!("{TITLE}\n"))?),
        ("body".into(), file(w, "body.md", CLEAN)?),
    ];
    let verb = DeliverVerb::Prepare(Prepare {
        mode: "pr".into(),
        from: PathBuf::new(),
        audience: None,
        destination: Some("harbor#42".into()),
        run: Some(RUN.into()),
        invocation: None,
        parts,
    });
    let (out, exit) = deliver(w, verb, at)?;
    assert_eq!(exit, 0, "{out}");
    ids(w)
        .into_iter()
        .find(|id| !before.contains(id))
        .ok_or_else(|| format!("no new candidate\n{out}").into())
}

#[test]
fn the_hook_passes_a_bundle_only_when_every_part_is_the_candidates() -> TestResult {
    let w = helpers::kb(&[("pr.toml", PR), ("guard.toml", GUARD)])?;
    let id = bundle(&w, NOW + 60)?;
    check(&w, &id, NOW + 120)?;
    let body = file(&w, "post.md", CLEAN)?;
    let same = format!(
        "gh pr create --title \"{TITLE}\" --body-file {}",
        show(&body)
    );
    assert_eq!(guard(&w, &same)?, None, "the candidate's parts were denied");
    let retitled = format!(
        "gh pr create --title \"Another title\" --body-file {}",
        show(&body)
    );
    assert!(guard(&w, &retitled)?.is_some(), "a changed title passed");
    let other = file(&w, "other.md", "Something else entirely.\n")?;
    let rebodied = format!(
        "gh pr create --title \"{TITLE}\" --body-file {}",
        show(&other)
    );
    assert!(guard(&w, &rebodied)?.is_some(), "a changed body passed");
    let missing = format!("gh pr create --body-file {}", show(&body));
    assert!(
        guard(&w, &missing)?.is_some(),
        "a call without the title passed"
    );
    Ok(())
}

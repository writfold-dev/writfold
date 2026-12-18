//! `kb repos` and partial clones (design section 6): one row per cited
//! repository (`local`, `partial` or `missing`) with how its clone was
//! found; a partial clone's code citations read as unverifiable
//! (by blob id, #182) instead of failing `stale`, and any other Git failure
//! in one repository degrades only that repository's citations.
mod support;

use support::{TestResult, World, git, world};
use writfold_kb::Verb;

/// A token citing `src/ledger.rs:1-2` of the code repository's HEAD as
/// `repo=<name>`, with `extra` fields.
fn token(w: &World, name: &str, extra: &str) -> TestResult<String> {
    let rev = git(&w.code, &["rev-parse", "HEAD"])?;
    let blob = git(&w.code, &["rev-parse", "HEAD:src/ledger.rs"])?;
    Ok(format!(
        "⟦cite kind=code repo={name} rev={rev} path=src/ledger.rs L=1-2 blob={blob}{extra}⟧"
    ))
}

/// A world whose KB also cites `lazy` (a `--filter=blob:none` bare clone of
/// the code repository, mapped) and `ghost` (no clone anywhere).
fn cited() -> TestResult<World> {
    let w = world(&[])?;
    git(&w.code, &["config", "uploadpack.allowFilter", "true"])?;
    let lazy = w.base.join("lazy.git");
    let url = format!("file://{}", w.code.display());
    let to = lazy.display().to_string();
    git(
        &w.base,
        &["clone", "-q", "--bare", "--filter=blob:none", &url, &to],
    )?;
    let map = w.kb.join(".git/writfold/repos");
    let mut text = std::fs::read_to_string(&map)?;
    text.push_str(&format!("lazy {to}\n"));
    std::fs::write(&map, text)?;
    let note = format!(
        "# Repositories\n\n{}\n{}\n{}\n",
        token(&w, "lazy", "")?,
        token(&w, "ghost", " url=https://example.invalid/org/ghost.git")?,
        token(&w, "ghost", "")?,
    );
    std::fs::write(w.kb.join("lantern/repos.md"), note)?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-q", "-m", "repos"])?;
    Ok(w)
}

fn row<'a>(text: &'a str, id: &str) -> TestResult<&'a str> {
    let at = format!("repo {id} ");
    let start = text
        .find(&at)
        .ok_or_else(|| format!("no row for {id} in\n{text}"))?;
    let rest = &text[start..];
    let end = rest[1..].find("\nrepo ").map_or(rest.len(), |n| n + 1);
    Ok(&rest[..end])
}

#[test]
fn every_cited_repository_has_a_row() -> TestResult {
    let w = cited()?;
    let (text, code) = w.run(&w.request(Verb::Repos {
        missing: false,
        need_blobs: false,
    }))?;
    assert_eq!(code, 2, "{text}");
    let demo = row(&text, "demo-service")?;
    assert!(
        demo.starts_with("repo demo-service [local] tokens="),
        "{demo}"
    );
    assert!(
        demo.contains("\n  resolved: map @<WORLD>/demo-service/.git\n"),
        "{demo}"
    );
    assert!(demo.contains("\n  target: HEAD "), "{demo}");
    assert!(demo.contains("\n  fetched: none"), "{demo}");
    let lazy = row(&text, "lazy")?;
    assert!(lazy.starts_with("repo lazy [partial] tokens=1"), "{lazy}");
    assert!(lazy.contains("resolved: map @<WORLD>/lazy.git"), "{lazy}");
    let ghost = row(&text, "ghost")?;
    assert!(
        ghost.starts_with("repo ghost [missing] tokens=2 @lantern/repos.md:4"),
        "{ghost}"
    );
    assert!(
        ghost.contains("\n  url: https://example.invalid/org/ghost.git"),
        "{ghost}"
    );
    assert!(!ghost.contains("resolved:"), "{ghost}");
    assert!(text.contains(" repos=3 missing=1 partial=1 "), "{text}");
    Ok(())
}

#[test]
fn missing_filters_and_json_has_a_stable_shape() -> TestResult {
    let w = cited()?;
    let mut request = w.request(Verb::Repos {
        missing: true,
        need_blobs: false,
    });
    request.json = true;
    let (text, code) = w.run(&request)?;
    assert_eq!(code, 2);
    let body: serde_json::Value = serde_json::from_str(&text)?;
    assert_eq!(body["verb"], "repos");
    let rows = body["rows"].as_array().ok_or("rows")?;
    assert_eq!(rows.len(), 1, "{text}");
    assert_eq!(rows[0]["kind"], "repo");
    assert_eq!(rows[0]["id"], "ghost");
    assert_eq!(rows[0]["status"], "missing");
    assert_eq!(rows[0]["text"], "tokens=2");
    assert_eq!(rows[0]["more"][0]["label"], "url");
    assert_eq!(
        rows[0]["more"][0]["text"],
        "https://example.invalid/org/ghost.git"
    );
    assert_eq!(body["trailer"]["counts"]["missing"], 1);
    assert_eq!(body["trailer"]["counts"]["repos"], 3);
    Ok(())
}

#[test]
fn no_missing_repository_exits_zero() -> TestResult {
    let w = world(&[])?;
    let (text, code) = w.run(&w.request(Verb::Repos {
        missing: true,
        need_blobs: false,
    }))?;
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("repo "), "{text}");
    assert!(text.contains(" repos=1 missing=0 partial=0 "), "{text}");
    Ok(())
}

#[test]
fn fetch_time_is_reported() -> TestResult {
    let w = world(&[])?;
    std::fs::write(w.code.join(".git/FETCH_HEAD"), "")?;
    let (text, _) = w.run(&w.request(Verb::Repos {
        missing: false,
        need_blobs: false,
    }))?;
    let demo = row(&text, "demo-service")?;
    assert!(!demo.contains("fetched: none"), "{demo}");
    assert!(demo.contains("\n  fetched: 20"), "{demo}");
    Ok(())
}

fn stale(w: &World) -> TestResult<(String, u8)> {
    w.run(&w.request(Verb::Stale {
        scope: None,
        offline: false,
        cached: false,
    }))
}

/// #182: a partial clone decides by blob id: the cited blob at the cited
/// path is fresh without its bytes; another blob it lacks is
/// unverifiable (blob-not-local), never changed.
#[test]
fn a_partial_clone_decides_by_blob_id() -> TestResult {
    let w = cited()?;
    let other = git(&w.code, &["rev-parse", "HEAD:src/batch.rs"])?;
    let rev = git(&w.code, &["rev-parse", "HEAD"])?;
    let note = std::fs::read_to_string(w.kb.join("lantern/repos.md"))?;
    let extra = format!(
        "\u{27e6}cite kind=code repo=lazy rev={rev} path=src/ledger.rs L=1-2 blob={other}\u{27e7}\n"
    );
    std::fs::write(w.kb.join("lantern/repos.md"), format!("{note}{extra}"))?;
    git(&w.kb, &["commit", "-qam", "other blob"])?;
    let (text, code) = stale(&w)?;
    assert_eq!(code, 2, "{text}");
    assert!(
        !text
            .lines()
            .any(|l| !l.starts_with('#') && l.contains("@lantern/repos.md:3")),
        "the same blob reads fresh: {text}"
    );
    let differs = text
        .lines()
        .find(|l| l.contains("@lantern/repos.md:6"))
        .ok_or("differing row")?;
    assert!(
        differs.contains("[unverifiable]") && differs.contains("blob-not-local"),
        "{differs}"
    );
    let ghost = text
        .lines()
        .find(|l| l.contains("@lantern/repos.md:4"))
        .ok_or("ghost row")?;
    assert!(ghost.contains("repo-not-local"), "{ghost}");
    // The other repository's citations are still checked.
    assert!(text.contains("[gone]"), "{text}");
    Ok(())
}

#[test]
fn a_git_failure_degrades_only_its_repository() -> TestResult {
    let w = cited()?;
    // The clone no longer reads as partial and its HEAD tree is corrupt:
    // Git exits non-zero on the path lookup, and only this repository's
    // citations say so. (Not a lazy fetch that cannot happen: whether that
    // fails or answers "missing" depends on the Git version.)
    let lazy = w.base.join("lazy.git");
    std::fs::remove_dir_all(&lazy)?;
    git(
        &w.base,
        &["init", "-q", "--bare", &lazy.display().to_string()],
    )?;
    let url = format!("file://{}", w.code.display());
    let fetch = ["-c", "fetch.unpackLimit=100000", "fetch", "-q", &url];
    git(
        &lazy,
        &[fetch.as_slice(), &["+refs/heads/*:refs/heads/*"]].concat(),
    )?;
    let tree = git(&lazy, &["rev-parse", "HEAD^{tree}"])?;
    let object = lazy.join("objects").join(&tree[..2]).join(&tree[2..]);
    assert!(object.is_file(), "the tree is stored loose: {object:?}");
    std::fs::remove_file(&object)?;
    std::fs::write(&object, "not a zlib stream")?;
    assert!(!writfold_kb::stale::repos::partial(&lazy));
    let (text, code) = stale(&w)?;
    assert_eq!(code, 2, "{text}");
    let lazy = text
        .lines()
        .find(|l| l.contains("@lantern/repos.md:3"))
        .ok_or("lazy row")?;
    assert!(lazy.contains("[unverifiable]"), "{lazy}");
    assert!(lazy.contains("git-error: "), "{lazy}");
    assert!(text.contains("[gone]"), "{text}");
    Ok(())
}

/// #577: a blob the tree names but Git cannot fetch (the promisor remote is
/// out of reach, and the marking sits where the textual check does not see
/// it) is unverifiable, never `[moved]`.
#[test]
fn an_unfetchable_blob_is_unverifiable_never_moved() -> TestResult {
    let w = cited()?;
    let config = w.base.join("lazy.git/config");
    let text = std::fs::read_to_string(&config)?;
    let gone = w.base.join("no-such-remote.git");
    let plain: String = text
        .lines()
        .filter(|l| !l.contains("promisor") && !l.contains("partialclone"))
        .map(|l| match l.trim_start().starts_with("url = ") {
            true => format!("\turl = {}\n", gone.display()),
            false => format!("{l}\n"),
        })
        .collect();
    std::fs::write(&config, format!("{plain}[include]\n\tpath = marked\n"))?;
    std::fs::write(
        w.base.join("lazy.git/marked"),
        "[remote \"origin\"]\n\tpromisor = true\n",
    )?;
    assert!(!writfold_kb::stale::repos::partial(
        &w.base.join("lazy.git")
    ));
    let (text, _) = stale(&w)?;
    let lazy = text
        .lines()
        .find(|l| l.contains("@lantern/repos.md:3"))
        .ok_or("lazy row")?;
    assert!(!lazy.contains("[moved]"), "{lazy}");
    assert!(lazy.contains("[unverifiable]"), "{lazy}");
    assert!(lazy.contains("git-error: "), "{lazy}");
    assert!(text.contains("[gone]"), "{text}");
    Ok(())
}

//! A definition file that does not read is never read as no definition
//! (#1659): with any one or any two of them broken, every verdict
//! `find --where`, `--expect none` and `vocab check` give is the one they
//! give with the files readable, or "cannot be told", and `vocab check`
//! reports no fault of a file that reads. The same with a vocabulary folder
//! that cannot be listed, at any level. Small KBs are drawn from a seed: a
//! chain of three kinds with fields and requirements on any of them, and
//! namespaces two deep whose kinds and lifecycle shadow the root's.
#![cfg(unix)]

#[path = "unread_definition/drawn.rs"]
mod drawn;
mod support;

use drawn::{SEEDS, Said, build, other_verdicts, said};

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use support::vocab::{kind, put, relation};
use support::{TestResult, World, git, world};

/// One thing done to the vocabulary.
#[derive(Clone, Debug)]
enum Break {
    /// The file does not parse.
    File(String),
    /// The folder is given these permissions: none at all, or no right to
    /// look into it while it can still be listed.
    Folder(String, u32),
}

impl Break {
    fn path(&self) -> &str {
        match self {
            Self::File(path) | Self::Folder(path, _) => path,
        }
    }
}

/// Every break of one KB: each file, and each folder at every level.
fn breaks(definitions: &[String]) -> Vec<Break> {
    let mut folders = std::collections::BTreeSet::new();
    for path in definitions {
        let mut at = Path::new(path).parent();
        while let Some(dir) = at.filter(|d| !d.ends_with("vocabulary")) {
            folders.insert(dir.to_string_lossy().into_owned());
            at = dir.parent();
        }
    }
    let mut out: Vec<Break> = definitions.iter().cloned().map(Break::File).collect();
    for folder in folders {
        out.extend([0o000, 0o600].map(|mode| Break::Folder(folder.clone(), mode)));
    }
    out
}

fn set_mode(path: &Path, mode: u32) -> TestResult {
    let permissions = std::fs::Permissions::from_mode(mode);
    Ok(std::fs::set_permissions(path, permissions)?)
}

/// Does `what`, asks, and puts the KB back: the files are committed broken,
/// the folders' permissions only then taken away.
fn broken(w: &World, what: &[&Break]) -> TestResult<Said> {
    let mut committed = false;
    for one in what {
        if let Break::File(path) = one {
            std::fs::write(w.kb.join(path), "schema = \"writfold-")?;
            committed = true;
        }
    }
    if committed {
        git(&w.kb, &["commit", "-qam", "broken"])?;
    }
    // The deepest first, so that a folder above can still be passed through.
    let mut folders: Vec<(&String, u32)> = (what.iter())
        .filter_map(|b| match b {
            Break::Folder(path, mode) => Some((path, *mode)),
            Break::File(_) => None,
        })
        .collect();
    folders.sort_by(|a, b| b.0.cmp(a.0));
    for (path, mode) in &folders {
        set_mode(&w.kb.join(path), *mode)?;
    }
    let said = said(w);
    for (path, _) in folders.iter().rev() {
        set_mode(&w.kb.join(path), 0o755)?;
    }
    if committed {
        git(&w.kb, &["reset", "-q", "--hard", "HEAD~1"])?;
    }
    said
}

/// The verdicts that turned with `what` broken, on one KB.
fn turned(w: &World, readable: &Said, what: &[&Break]) -> TestResult<Vec<String>> {
    let said = broken(w, what)?;
    let mut other = other_verdicts(readable, &said);
    other.extend(
        (said.faults.iter())
            .filter(|f| !readable.faults.contains(f))
            .filter(|f| !what.iter().any(|b| f.contains(b.path())))
            .cloned(),
    );
    Ok(other)
}

/// Which sets of breaks of a KB are tried.
#[derive(Clone, Copy, PartialEq)]
enum Sets {
    Singly,
    /// Every `step`th pair, counting from the seed.
    Pairs {
        step: usize,
    },
}

/// The sets of one seed that turned a verdict, each with what turned.
fn never_flips(seed: u64, sets: Sets) -> TestResult<Vec<(Vec<Break>, Vec<String>)>> {
    let (w, definitions) = build(seed)?;
    let readable = said(&w)?;
    let breaks = breaks(&definitions);
    let mut tried: Vec<Vec<&Break>> = Vec::new();
    match sets {
        Sets::Singly => tried.extend(breaks.iter().map(|b| vec![b])),
        Sets::Pairs { step } => {
            let pairs = breaks.iter().enumerate().flat_map(|(at, first)| {
                (breaks.iter().skip(at + 1))
                    .filter(|second| second.path() != first.path())
                    .map(move |second| vec![first, second])
            });
            let from = usize::try_from(seed).unwrap_or(0) % step;
            tried.extend(pairs.skip(from).step_by(step));
        }
    }
    let mut out = Vec::new();
    for what in tried {
        let other = turned(&w, &readable, &what)?;
        if !other.is_empty() {
            out.push((what.into_iter().cloned().collect(), other));
        }
    }
    Ok(out)
}

/// Fails with the count of the sets that turned a verdict, those of broken
/// files alone apart, and the first of each.
fn none_turns(seeds: impl IntoIterator<Item = u64>, sets: Sets) -> TestResult {
    let mut found = Vec::new();
    for seed in seeds {
        found.extend(
            never_flips(seed, sets)?
                .into_iter()
                .map(|(what, other)| (seed, what, other)),
        );
    }
    let (files, folders): (Vec<_>, Vec<_>) = found
        .iter()
        .partition(|(_, what, _)| what.iter().all(|b| matches!(b, Break::File(_))));
    assert!(
        found.is_empty(),
        "{} sets turned a verdict: {} of broken files alone, {} with a folder; {:?} {:?}",
        found.len(),
        files.len(),
        folders.len(),
        files.first(),
        folders.first(),
    );
    Ok(())
}

/// A user who may read anything cannot be refused a folder.
fn permissions_bind() -> TestResult<bool> {
    let w = world(&[])?;
    set_mode(&w.kb, 0o000)?;
    let bound = std::fs::read_dir(&w.kb).is_err();
    set_mode(&w.kb, 0o755)?;
    Ok(bound)
}

/// Do `run`, the test called `test`, bound by permissions. The unit gate runs
/// as root, which reads any folder unless it gives that up: there the test is
/// run again without the two capabilities.
fn bound(test: &str, run: impl FnOnce() -> TestResult) -> TestResult {
    const AGAIN: &str = "WRITFOLD_TEST_BOUND";
    if permissions_bind()? {
        return run();
    }
    if std::env::var_os(AGAIN).is_some() {
        return Err("root reads every folder even without the capabilities".into());
    }
    let out = std::process::Command::new("setpriv")
        .arg("--bounding-set=-dac_override,-dac_read_search")
        .arg(std::env::current_exe()?)
        .args([test, "--exact"])
        .env(AGAIN, "1")
        .output()?;
    let said = String::from_utf8_lossy(&out.stdout);
    match out.status.success() && said.contains("1 passed") {
        true => Ok(()),
        false => Err(format!("{said}{}", String::from_utf8_lossy(&out.stderr)).into()),
    }
}

/// Two seeds whose KBs meet a namespace's shadow of the root.
const GATE: [u64; 2] = [7, 9];

/// The unit gate's share is those two, under a minute. For a change to how
/// names resolve, `WRITFOLD_EVERY_BREAK=1` tries every seed and every fourth
/// pair, for some minutes.
fn share(step: usize) -> (Vec<u64>, usize) {
    match std::env::var_os("WRITFOLD_EVERY_BREAK") {
        Some(_) => ((0..SEEDS).collect(), 4),
        None => (GATE.to_vec(), step),
    }
}

#[test]
fn a_break_never_turns_a_verdict_into_the_other_one() -> TestResult {
    bound("a_break_never_turns_a_verdict_into_the_other_one", || {
        none_turns(share(1).0, Sets::Singly)
    })
}

#[test]
fn nor_do_two_breaks_at_once() -> TestResult {
    let (seeds, step) = share(29);
    bound("nor_do_two_breaks_at_once", || {
        none_turns(seeds, Sets::Pairs { step })
    })
}

/// A namespace's folder that cannot be listed while the root declares the
/// same name: the name is not the root's.
#[test]
fn an_unlisted_namespace_never_gives_way_to_the_root() -> TestResult {
    bound(
        "an_unlisted_namespace_never_gives_way_to_the_root",
        unlisted_beside_the_root,
    )
}

fn unlisted_beside_the_root() -> TestResult {
    let w = world(&[])?;
    let file = |dir: &str, name: &str| format!(".writfold/vocabulary/{dir}/{name}.toml");
    let life = |from: &str, to: &str| {
        format!(
            "schema = \"writfold-lifecycle/1\"\nlifecycle = \"flow\"\nstates = [\"{from}\", \"{to}\"]\nedges = [\"{from} -> {to}\"]\nfinal = [\"{to}\"]\n"
        )
    };
    put(
        &w,
        &file("kinds", "infra/web"),
        &kind("web", "lifecycle = \"flow\"\n"),
    )?;
    put(
        &w,
        &file("lifecycles", "infra/flow"),
        &life("planned", "live"),
    )?;
    put(&w, &file("lifecycles", "flow"), &life("open", "shut"))?;
    put(
        &w,
        "inventory/assets/a0.json",
        "{\"id\": \"a0\", \"kind\": \"infra/web\", \"name\": \"a0\", \"lifecycle\": \"open\"}\n",
    )?;
    let readable = said(&w)?;
    assert_eq!(readable.listed.get("a0"), Some(&"misfit".to_owned()));
    for mode in [0o000, 0o600] {
        let folder = Break::Folder(".writfold/vocabulary/infra".into(), mode);
        let other = turned(&w, &readable, &[&folder])?;
        assert_eq!(other, Vec::<String>::new(), "mode {mode:o}");
    }
    Ok(())
}

/// The case the draw met first in review: a boolean that only a hidden
/// ancestor types is not told missing.
#[test]
fn a_required_key_typed_by_a_hidden_ancestor() -> TestResult {
    let w = world(&[])?;
    let file = |name: &str| format!(".writfold/vocabulary/kinds/{name}.toml");
    put(
        &w,
        &file("service"),
        &kind("service", "[field.flag]\ntype = \"boolean\"\n"),
    )?;
    let job = kind("job", "is_a = \"service\"\nrequired = [\"flag\"]\n");
    put(&w, &file("job"), &job)?;
    put(
        &w,
        "inventory/assets/a0.json",
        "{\"id\": \"a0\", \"kind\": \"job\", \"name\": \"a0\", \"flag\": false}\n",
    )?;
    let readable = said(&w)?;
    let hidden = broken(
        &w,
        &[&Break::File(
            ".writfold/vocabulary/kind-service.vocab".into(),
        )],
    )?;
    assert_eq!(other_verdicts(&readable, &hidden), Vec::<String>::new());
    Ok(())
}

/// A directory that cannot be listed has no file to name: no verdict turns,
/// and no name it may declare is reported undefined.
#[test]
fn a_directory_that_cannot_be_listed_hides_and_never_flips() -> TestResult {
    let (w, definitions) = build(0)?;
    let readable = said(&w)?;
    // 1. Root `.writfold/vocabulary` replaced by a file (ENOTDIR).
    let at = ".writfold/vocabulary";
    std::fs::remove_dir_all(w.kb.join(at))?;
    std::fs::write(w.kb.join(at), "not a directory\n")?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-qm", "unlisted"])?;
    let hidden = said(&w)?;
    assert_eq!(
        other_verdicts(&readable, &hidden),
        Vec::<String>::new(),
        "{at}, of {} definitions",
        definitions.len()
    );
    let undefined: Vec<&String> = (hidden.faults.iter())
        .filter(|f| f.starts_with("error[ref.undefined]") && !readable.faults.contains(f))
        .collect();
    assert!(undefined.is_empty(), "{at}: {undefined:?}");
    git(&w.kb, &["reset", "-q", "--hard", "HEAD~1"])?;
    // 2. Namespace folder `.writfold/vocabulary/infra` unreadable (EACCES).
    let folder = Break::Folder(".writfold/vocabulary/infra".into(), 0o000);
    assert_eq!(turned(&w, &readable, &[&folder])?, Vec::<String>::new());
    Ok(())
}

/// A short word of a namespace's relation is not the root's kind of that
/// name while the kinds cannot be listed.
#[test]
fn a_namespace_word_is_not_the_root_kind_while_kinds_are_unlisted() -> TestResult {
    let w = world(&[])?;
    let file = |dir: &str, name: &str| format!(".writfold/vocabulary/{dir}/{name}.toml");
    put(&w, &file("kinds", "service"), &kind("service", ""))?;
    put(&w, &file("kinds", "infra/service"), &kind("service", ""))?;
    put(&w, &file("kinds", "team"), &kind("team", ""))?;
    let held = "from = [\"service\"]\nto = [\"team\"]\neach_from = \"some\"\n";
    put(
        &w,
        &file("relations", "infra/held"),
        &relation("held", held),
    )?;
    put(
        &w,
        "inventory/assets/a0.json",
        "{\"id\": \"a0\", \"kind\": \"service\", \"name\": \"a0\"}\n",
    )?;
    let readable = said(&w)?;
    let folder = Break::Folder(".writfold/vocabulary/infra".into(), 0o000);
    assert_eq!(turned(&w, &readable, &[&folder])?, Vec::<String>::new());
    Ok(())
}

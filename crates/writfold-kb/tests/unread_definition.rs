//! A definition file that does not read is never read as no definition
//! (#1659): with any one or any two of them broken, every verdict
//! `find --where`, `--expect none` and `vocab check` give is the one they
//! give with the files readable, or "cannot be told", and `vocab check`
//! reports no fault of a file that reads. Small KBs are drawn from a seed:
//! a chain of three kinds with fields and requirements on any of them, and
//! a namespace whose `service` shadows the root's.
mod support;

use serde_json::Value;
use std::collections::BTreeMap;
use support::vocab::{kind, put, relation};
use support::{TestResult, World, git, world};
use writfold_kb::{Expect, Verb};

/// The KBs tried; each breaks every one of its definitions, and every
/// pair that shares a seed's draw, in turn.
const SEEDS: u64 = 12;

/// The expressions asked of every KB. `fit:untyped` is not among those
/// compared: an untyped record is the "cannot be told" answer itself.
const ATOMS: [&str; 11] = [
    "fit:fits",
    "fit:misfit",
    "fit:free",
    "has:flag",
    "has:tags",
    "has:owner",
    "out:owned-by",
    "is:service",
    "in:owned-by",
    "is:infra/service",
    "out:owned-by=a0",
];

/// A linear congruential draw: the same KB from the same seed.
struct Draw(u64);

impl Draw {
    fn of(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33).checked_rem(n).unwrap_or(0)
    }

    fn one<'a>(&mut self, of: &[&'a str]) -> &'a str {
        let at = usize::try_from(self.of(of.len() as u64)).unwrap_or(0);
        of.get(at).copied().unwrap_or_default()
    }
}

/// The definition files of one KB, as (path, text).
fn definitions(d: &mut Draw) -> Vec<(String, String)> {
    let file = |dir: &str, name: &str| format!(".writfold/vocabulary/{dir}/{name}.toml");
    let fields =
        "[field.flag]\ntype = \"boolean\"\n[field.tags]\ntype = \"list\"\nitems = \"string\"\n";
    let required = ["", "required = [\"owner\"]\n", "required = [\"flag\"]\n"];
    let life = ["", "lifecycle = \"tie\"\n"];
    let top = format!("{}{}{fields}", d.one(&required), d.one(&life));
    let mid = format!(
        "is_a = \"service\"\n{}{}",
        d.one(&required),
        d.one(&["", "", "lifecycle = \"tie\"\n"])
    );
    let leaf = format!("is_a = \"job\"\n{}", d.one(&required));
    let own = format!("{}{}", d.one(&required), d.one(&["", fields]));
    let each = d.one(&["one", "some", "at-most-one"]);
    let link_life = d.one(&["", "lifecycle = \"tie\"\n"]);
    let from = d.one(&["service", "job", "infra/service"]);
    let owned =
        format!("from = [\"{from}\"]\nto = [\"team\"]\neach_from = \"{each}\"\n{link_life}");
    vec![
        (file("kinds", "service"), kind("service", &top)),
        (file("kinds", "job"), kind("job", &mid)),
        (file("kinds", "cron"), kind("cron", &leaf)),
        (file("kinds", "team"), kind("team", "")),
        (file("kinds", "infra/service"), kind("service", &own)),
        (
            file("kinds", "infra/worker"),
            kind("worker", "is_a = \"service\"\n"),
        ),
        (file("relations", "owned-by"), relation("owned-by", &owned)),
        (
            file("lifecycles", "tie"),
            "schema = \"writfold-lifecycle/1\"\nlifecycle = \"tie\"\nstates = [\"explicit\", \"ended\"]\nedges = [\"explicit -> ended\"]\nfinal = [\"ended\"]\n".to_owned(),
        ),
    ]
}

/// A KB of a few assets and links, its definitions all readable.
fn build(seed: u64) -> TestResult<(World, Vec<String>)> {
    let mut d = Draw(seed);
    let w = world(&[])?;
    for dir in ["inventory/assets", "inventory/relationships"] {
        for entry in std::fs::read_dir(w.kb.join(dir))? {
            std::fs::remove_file(entry?.path())?;
        }
    }
    let definitions = definitions(&mut d);
    for (path, text) in &definitions {
        put(&w, path, text)?;
    }
    for n in 0..7 {
        let kind = d.one(&[
            "service",
            "job",
            "cron",
            "team",
            "infra/service",
            "infra/worker",
            "stray",
        ]);
        let more = [
            d.one(&["", ", \"owner\": \"t\""]),
            d.one(&["", ", \"flag\": false", ", \"flag\": \"on\""]),
            d.one(&["", ", \"tags\": []", ", \"tags\": [\"a\"]"]),
            d.one(&[
                "",
                ", \"lifecycle\": \"explicit\"",
                ", \"lifecycle\": \"gone\"",
            ]),
        ]
        .concat();
        let text =
            format!("{{\"id\": \"a{n}\", \"kind\": \"{kind}\", \"name\": \"a{n}\"{more}}}\n");
        put(&w, &format!("inventory/assets/a{n}.json"), &text)?;
    }
    for n in 0..3 {
        let (from, to) = (d.of(7), d.of(7));
        let status = d.one(&["explicit", "ended", "closed"]);
        let text = format!(
            "{{\"type\": \"owned-by\", \"from\": \"a{from}\", \"to\": \"a{to}\", \"status\": \"{status}\"}}\n"
        );
        put(&w, &format!("inventory/relationships/r{n}.json"), &text)?;
    }
    Ok((w, definitions.into_iter().map(|(path, _)| path).collect()))
}

/// One `find --where`, or `None` when the expression is refused.
fn find(w: &World, expr: &str, want: Option<Expect>) -> TestResult<Option<Value>> {
    let mut request = w.request(Verb::FindWhere {
        expr: expr.into(),
        want,
    });
    request.json = true;
    request.budget = writfold_kb::MAX_BUDGET;
    match writfold_kb::run(&request) {
        Ok(out) => Ok(Some(serde_json::from_str(&out.text)?)),
        Err(writfold_kb::error::KbError::Usage(_)) => Ok(None),
        Err(other) => Err(other.into()),
    }
}

/// What the verbs say of one KB.
#[derive(Default)]
struct Said {
    /// `(expression, id)` of every row of the expression and its negation.
    held: BTreeMap<(String, String), bool>,
    expect: BTreeMap<String, String>,
    /// `vocab=` of the records `vocab check` lists.
    listed: BTreeMap<String, String>,
    conforms: bool,
    /// The faults `vocab check` reports of definition files.
    faults: Vec<String>,
}

fn said(w: &World) -> TestResult<Said> {
    let mut out = Said::default();
    for atom in ATOMS {
        for (expr, held) in [(atom.to_owned(), true), (format!("!{atom}"), false)] {
            let Some(body) = find(w, &expr, None)? else {
                continue;
            };
            for row in body["rows"].as_array().into_iter().flatten() {
                let id = row["id"].as_str().unwrap_or_default().to_owned();
                out.held.insert((atom.to_owned(), id), held);
            }
        }
        if let Some(body) = find(w, atom, Some(Expect::None))? {
            let word = body["trailer"]["expect"].as_str().unwrap_or_default();
            out.expect.insert(atom.to_owned(), word.to_owned());
        }
    }
    let mut request = w.request(Verb::Vocab { check: true });
    request.budget = writfold_kb::MAX_BUDGET;
    let (text, _) = w.run(&request)?;
    for line in text.lines().filter(|l| l.contains(" !vocab=")) {
        let id = line.split(' ').nth(1).unwrap_or_default().to_owned();
        // A row may carry a second mark beside its fit.
        let words = line.split(" !vocab=").skip(1);
        let mut words: Vec<&str> = words.filter_map(|w| w.split(' ').next()).collect();
        words.sort_by_key(|w| *w != "misfit");
        let word = words.first().copied().unwrap_or_default().to_owned();
        out.listed.insert(id, word);
    }
    out.conforms = text.contains(" vocabulary=conforms ");
    out.faults = (text.lines())
        .filter(|l| l.starts_with("error[") || l.starts_with("warning["))
        .map(str::to_owned)
        .collect();
    Ok(out)
}

/// Every verdict of `broken` that is neither `readable`'s nor unknown.
fn other_verdicts(readable: &Said, broken: &Said) -> Vec<String> {
    let mut out = Vec::new();
    for ((atom, id), held) in &broken.held {
        if readable.held.get(&(atom.clone(), id.clone())) == Some(&!held) {
            out.push(format!("{atom} of {id}: {held}"));
        }
    }
    for (atom, word) in &broken.expect {
        // An expression the readable KB refuses has no verdict to match.
        let other = readable.expect.get(atom).is_some_and(|was| was != word);
        if word != "unknown" && other {
            out.push(format!("{atom} --expect none: {word}"));
        }
    }
    let ids = readable.listed.keys().chain(broken.listed.keys());
    for id in ids {
        let (was, is) = (readable.listed.get(id), broken.listed.get(id));
        let told = !matches!(is.map(String::as_str), Some("untyped" | "unknown"));
        if is != was && told {
            out.push(format!("vocab check of {id}: {is:?}, readable {was:?}"));
        }
    }
    if broken.conforms {
        out.push("vocab check says conforms".into());
    }
    out
}

/// Breaks `paths` in one commit, asks, and takes the commit back.
fn broken(w: &World, paths: &[&String]) -> TestResult<Said> {
    for path in paths {
        std::fs::write(w.kb.join(path), "schema = \"writfold-")?;
    }
    git(&w.kb, &["commit", "-qam", "broken"])?;
    let said = said(w)?;
    git(&w.kb, &["reset", "-q", "--hard", "HEAD~1"])?;
    Ok(said)
}

fn hidden_never_flips(seed: u64, pairs: bool) -> TestResult {
    let (w, definitions) = build(seed)?;
    let readable = said(&w)?;
    for (at, first) in definitions.iter().enumerate() {
        let mut sets = vec![vec![first]];
        if pairs {
            sets = (definitions.iter().skip(at + 1))
                .map(|second| vec![first, second])
                .collect();
        }
        for paths in sets {
            let said = broken(&w, &paths)?;
            let mut other = other_verdicts(&readable, &said);
            other.extend(
                (said.faults.iter())
                    .filter(|f| !readable.faults.contains(f))
                    .filter(|f| !paths.iter().any(|p| f.contains(p.as_str())))
                    .cloned(),
            );
            assert!(other.is_empty(), "seed {seed}, {paths:?} broken: {other:?}");
        }
    }
    Ok(())
}

#[test]
fn a_broken_definition_never_turns_a_verdict_into_the_other_one() -> TestResult {
    (0..SEEDS).try_for_each(|seed| hidden_never_flips(seed, false))
}

#[test]
fn nor_do_two_broken_at_once() -> TestResult {
    (0..SEEDS / 4).try_for_each(|seed| hidden_never_flips(seed, true))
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
    let hidden = broken(&w, &[&file("service")])?;
    assert_eq!(other_verdicts(&readable, &hidden), Vec::<String>::new());
    Ok(())
}

/// A directory that cannot be listed has no file to name: no verdict turns,
/// and no name it may declare is reported undefined.
#[test]
fn a_directory_that_cannot_be_listed_hides_and_never_flips() -> TestResult {
    let (w, definitions) = build(0)?;
    let readable = said(&w)?;
    for dir in ["kinds", "relations", "lifecycles"] {
        let at = format!(".writfold/vocabulary/{dir}");
        std::fs::remove_dir_all(w.kb.join(&at))?;
        std::fs::write(w.kb.join(&at), "not a directory\n")?;
        git(&w.kb, &["add", "-A"])?;
        git(&w.kb, &["commit", "-qm", "unlisted"])?;
        let hidden = said(&w)?;
        assert_eq!(
            other_verdicts(&readable, &hidden),
            Vec::<String>::new(),
            "{dir}, of {} definitions",
            definitions.len()
        );
        let undefined: Vec<&String> = (hidden.faults.iter())
            .filter(|f| f.starts_with("error[ref.undefined]") && !readable.faults.contains(f))
            .collect();
        assert!(undefined.is_empty(), "{dir}: {undefined:?}");
        git(&w.kb, &["reset", "-q", "--hard", "HEAD~1"])?;
    }
    Ok(())
}

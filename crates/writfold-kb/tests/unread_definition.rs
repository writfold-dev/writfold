//! A definition file that does not read is never read as no definition
//! (#1659): with any one of them broken, every verdict `find --where`,
//! `--expect none` and `vocab check` give is the one they give with the
//! file readable, or "cannot be told". Small KBs are drawn from a seed.
mod support;

use serde_json::Value;
use std::collections::BTreeMap;
use support::vocab::{kind, put, relation};
use support::{TestResult, World, git, world};
use writfold_kb::{Expect, Verb};

/// The KBs tried; each breaks every one of its definitions in turn.
const SEEDS: u64 = 12;

/// The expressions asked of every KB. `fit:untyped` is not among those
/// compared: an untyped record is the "cannot be told" answer itself.
const ATOMS: [&str; 9] = [
    "fit:fits",
    "fit:misfit",
    "fit:free",
    "has:flag",
    "has:tags",
    "has:owner",
    "out:owned-by",
    "is:service",
    "in:owned-by",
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
    let required = d.one(&["", "required = [\"owner\"]\n"]);
    let life = d.one(&["", "lifecycle = \"tie\"\n"]);
    let each = d.one(&["one", "some", "at-most-one"]);
    let link_life = d.one(&["", "lifecycle = \"tie\"\n"]);
    let owned =
        format!("from = [\"service\"]\nto = [\"team\"]\neach_from = \"{each}\"\n{link_life}");
    vec![
        (
            file("kinds", "service"),
            kind("service", &format!("{required}{life}{fields}")),
        ),
        (file("kinds", "job"), kind("job", "is_a = \"service\"\n")),
        (file("kinds", "team"), kind("team", "")),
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
    for n in 0..5 {
        let kind = d.one(&["service", "job", "team", "stray"]);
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
        let (from, to) = (d.of(5), d.of(5));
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
    let (text, _) = w.run(&w.request(Verb::Vocab { check: true }))?;
    for line in text.lines().filter(|l| l.contains(" !vocab=")) {
        let id = line.split(' ').nth(1).unwrap_or_default().to_owned();
        let word = line.rsplit('=').next().unwrap_or_default().to_owned();
        out.listed.insert(id, word);
    }
    out.conforms = text.contains(" vocabulary=conforms ");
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
        if is != was && is.map(String::as_str) != Some("untyped") {
            out.push(format!("vocab check of {id}: {is:?}, readable {was:?}"));
        }
    }
    if broken.conforms {
        out.push("vocab check says conforms".into());
    }
    out
}

#[test]
fn a_broken_definition_never_turns_a_verdict_into_the_other_one() -> TestResult {
    for seed in 0..SEEDS {
        let (w, definitions) = build(seed)?;
        let readable = said(&w)?;
        for path in definitions {
            put(&w, &path, "schema = \"writfold-")?;
            let broken = said(&w)?;
            let other = other_verdicts(&readable, &broken);
            assert!(other.is_empty(), "seed {seed}, {path} broken: {other:?}");
            git(&w.kb, &["revert", "--no-edit", "HEAD"])?;
        }
    }
    Ok(())
}

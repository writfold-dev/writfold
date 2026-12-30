//! The KBs the property draws from a seed, what the verbs say of one, and
//! which of two answers turned into the other.
use super::support::vocab::{kind, put, relation};
use super::support::{TestResult, World, world};
use serde_json::Value;
use std::collections::BTreeMap;
use writfold_kb::{Expect, Verb};

/// The KBs tried; each breaks every one of its definitions, and every
/// pair that shares a seed's draw, in turn.
pub(super) const SEEDS: u64 = 12;

/// The expressions asked of every KB. `fit:untyped` is not among those
/// compared: an untyped record is the "cannot be told" answer itself.
pub(super) const ATOMS: [&str; 14] = [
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
    "is:infra/edge/service",
    "out:infra/held",
    "in:infra/held",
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
    let tie = |states: [&str; 2]| {
        let [a, b] = states;
        format!(
            "schema = \"writfold-lifecycle/1\"\nlifecycle = \"tie\"\nstates = [\"{a}\", \"{b}\"]\nedges = [\"{a} -> {b}\"]\nfinal = [\"{b}\"]\n"
        )
    };
    let near = d.one(&["", "lifecycle = \"tie\"\n"]);
    let edge = format!("{}{near}", d.one(&required));
    let held_from = d.one(&["service", "worker", "edge/service"]);
    let held = format!("from = [\"{held_from}\"]\nto = [\"team\"]\neach_from = \"some\"\n");
    vec![
        (file("kinds", "service"), kind("service", &top)),
        (file("kinds", "job"), kind("job", &mid)),
        (file("kinds", "cron"), kind("cron", &leaf)),
        (file("kinds", "team"), kind("team", "")),
        (file("kinds", "infra/service"), kind("service", &own)),
        (
            file("kinds", "infra/worker"),
            kind("worker", &format!("is_a = \"service\"\n{near}")),
        ),
        (file("kinds", "infra/edge/service"), kind("service", &edge)),
        (
            file("kinds", "infra/edge/proxy"),
            kind("proxy", "is_a = \"service\"\n"),
        ),
        (file("relations", "infra/held"), relation("held", &held)),
        (file("relations", "owned-by"), relation("owned-by", &owned)),
        (file("lifecycles", "tie"), tie(["explicit", "ended"])),
        (file("lifecycles", "infra/tie"), tie(["planned", "live"])),
    ]
}

/// A KB of a few assets and links, its definitions all readable.
pub(super) fn build(seed: u64) -> TestResult<(World, Vec<String>)> {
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
    let mut actual_paths = Vec::new();
    collect_vocab(&w.kb, ".writfold/vocabulary", &mut actual_paths)?;
    actual_paths.sort();
    for n in 0..9 {
        let kind = d.one(&[
            "service",
            "job",
            "cron",
            "team",
            "infra/service",
            "infra/worker",
            "infra/edge/service",
            "infra/edge/proxy",
            "stray",
        ]);
        let more = [
            d.one(&["", ", \"owner\": \"t\""]),
            d.one(&["", ", \"flag\": false", ", \"flag\": \"on\""]),
            d.one(&["", ", \"tags\": []", ", \"tags\": [\"a\"]"]),
            d.one(&[
                "",
                ", \"lifecycle\": \"explicit\"",
                ", \"lifecycle\": \"planned\"",
                ", \"lifecycle\": \"gone\"",
            ]),
        ]
        .concat();
        let text =
            format!("{{\"id\": \"a{n}\", \"kind\": \"{kind}\", \"name\": \"a{n}\"{more}}}\n");
        put(&w, &format!("inventory/assets/a{n}.json"), &text)?;
    }
    for n in 0..3 {
        let (from, to) = (d.of(9), d.of(9));
        let status = d.one(&["explicit", "ended", "closed"]);
        let relation = d.one(&["owned-by", "owned-by", "infra/held"]);
        let text = format!(
            "{{\"type\": \"{relation}\", \"from\": \"a{from}\", \"to\": \"a{to}\", \"status\": \"{status}\"}}\n"
        );
        put(&w, &format!("inventory/relationships/r{n}.json"), &text)?;
    }
    Ok((w, actual_paths))
}

fn collect_vocab(kb: &std::path::Path, rel: &str, out: &mut Vec<String>) -> TestResult {
    let dir = kb.join(rel);
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(&dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let child = format!("{rel}/{name}");
        if entry.path().is_dir() {
            collect_vocab(kb, &child, out)?;
        } else if name.ends_with(".vocab") {
            out.push(child);
        }
    }
    Ok(())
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
pub(super) struct Said {
    /// `(expression, id)` of every row of the expression and its negation.
    pub(super) held: BTreeMap<(String, String), bool>,
    pub(super) expect: BTreeMap<String, String>,
    /// `vocab=` of the records `vocab check` lists.
    pub(super) listed: BTreeMap<String, String>,
    pub(super) conforms: bool,
    /// The faults `vocab check` reports of definition files.
    pub(super) faults: Vec<String>,
}

pub(super) fn said(w: &World) -> TestResult<Said> {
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
    let mut request = w.request(Verb::Vocab {
        check: true,
        rule: None,
    });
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
pub(super) fn other_verdicts(readable: &Said, broken: &Said) -> Vec<String> {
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

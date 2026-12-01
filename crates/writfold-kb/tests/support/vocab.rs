//! A vocabulary on the fixture KB (#276): files written under
//! `.writfold/vocabulary/`, records added or changed, and the verbs
//! that read them.
use super::{TestResult, World, git};
use writfold_kb::Verb;

/// Write one file of the KB (and its directories), then commit.
pub fn put(w: &World, path: &str, text: &str) -> TestResult {
    let full = w.kb.join(path);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(full, text)?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-q", "-m", "change"])?;
    Ok(())
}

pub fn kind(name: &str, extra: &str) -> String {
    format!(
        "schema = \"writfold-asset-kind/1\"\nkind = \"{name}\"\ndescription = \"A {name}\"\n{extra}"
    )
}

pub fn relation(name: &str, extra: &str) -> String {
    format!(
        "schema = \"writfold-relation/1\"\nrelation = \"{name}\"\ndescription = \"The {name}\"\n{extra}"
    )
}

pub const LIFE: &str = "schema = \"writfold-lifecycle/1\"\nlifecycle = \"svc\"\nstates = [\"planned\", \"active\", \"retired\"]\nedges = [\"planned -> active\"]\npast = [\"active -> retired\"]\nfinal = [\"retired\"]\n";

pub fn put_kind(w: &World, name: &str, extra: &str) -> TestResult {
    put(
        w,
        &format!(".writfold/vocabulary/kinds/{name}.toml"),
        &kind(name, extra),
    )
}

pub fn put_relation(w: &World, name: &str, extra: &str) -> TestResult {
    put(
        w,
        &format!(".writfold/vocabulary/relations/{name}.toml"),
        &relation(name, extra),
    )
}

/// An asset record of kind `kind` (none when empty), state `state`.
pub fn asset(id: &str, kind: &str, state: &str) -> String {
    let kind = match kind.is_empty() {
        true => String::new(),
        false => format!("\"kind\": \"{kind}\", "),
    };
    format!(
        "{{\"id\": \"{id}\", {kind}\"name\": \"{id}\", \"owner\": \"team-quay\", \"lifecycle\": \"{state}\"}}\n"
    )
}

pub fn put_asset(w: &World, id: &str, kind: &str, state: &str) -> TestResult {
    put(
        w,
        &format!("inventory/assets/{id}.json"),
        &asset(id, kind, state),
    )
}

pub fn link(w: &World, ty: &str, from: &str, to: &str) -> TestResult {
    let text = format!(
        "{{\"type\": \"{ty}\", \"from\": \"{from}\", \"to\": \"{to}\", \"status\": \"explicit\"}}\n"
    );
    put(
        w,
        &format!("inventory/relationships/{ty}__{from}__{to}.json"),
        &text,
    )
}

pub fn context(w: &World, target: &str) -> TestResult<(String, u8)> {
    let verb = Verb::Context {
        target: target.into(),
        depth: 1,
    };
    w.run(&w.request(verb))
}

pub fn verb(w: &World, verb: Verb) -> TestResult<(String, u8)> {
    w.run(&w.request(verb))
}

/// The row of `id` and its `vocab:` lines, from a read's text.
pub fn row_of<'a>(text: &'a str, id: &str) -> Vec<&'a str> {
    let mut lines = text.lines().skip_while(|l| !is_row(l, id));
    let mut out: Vec<&str> = lines.next().into_iter().collect();
    out.extend(lines.take_while(|l| l.starts_with("  vocab:")));
    out
}

fn is_row(line: &str, id: &str) -> bool {
    let mut words = line.split(' ');
    matches!(words.next(), Some("asset" | "relationship")) && words.next() == Some(id)
}

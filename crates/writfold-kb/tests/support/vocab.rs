//! A vocabulary on the fixture KB (#276): files written under
//! `.writfold/vocabulary/`, records added or changed, and the verbs
//! that read them.
use super::{TestResult, World, git};
use writfold_kb::Verb;

/// Write one file of the KB verbatim (and its directories), then commit.
pub fn put_raw(w: &World, path: &str, text: &str) -> TestResult {
    let full = w.kb.join(path);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(full, text)?;
    git(&w.kb, &["add", "-A"])?;
    git(&w.kb, &["commit", "-q", "--allow-empty", "-m", "change"])?;
    Ok(())
}

/// Write one file of the KB (and its directories), then commit.
/// Legacy `.writfold/vocabulary/{kinds,relations,lifecycles}/**/*.toml` test
/// fixtures are translated to `.vocab` files in the same namespace (#1815).
pub fn put(w: &World, path: &str, text: &str) -> TestResult {
    if let Some((dest, body)) = translate_legacy_vocab(path, text) {
        return put_raw(w, &dest, &body);
    }
    put_raw(w, path, text)
}

fn translate_legacy_vocab(path: &str, text: &str) -> Option<(String, String)> {
    let rest = path.strip_prefix(".writfold/vocabulary/")?;
    let (group, sub) = rest.split_once('/')?;
    if !matches!(group, "kinds" | "relations" | "lifecycles") || !sub.ends_with(".toml") {
        return None;
    }
    let without_ext = sub.trim_end_matches(".toml");
    let (ns, stem) = match without_ext.rsplit_once('/') {
        Some((ns, s)) => (ns, s),
        None => ("", without_ext),
    };
    let prefix = match group {
        "kinds" => "kind",
        "relations" => "rel",
        _ => "life",
    };
    let dest = if ns.is_empty() {
        format!(".writfold/vocabulary/{prefix}-{stem}.vocab")
    } else {
        format!(".writfold/vocabulary/{ns}/{prefix}-{stem}.vocab")
    };
    let dir = writfold_runtime::testdir::Dir::new("vocab-xlate").ok()?;
    let tmp_file = dir.join(path);
    if let Some(parent) = tmp_file.parent() {
        std::fs::create_dir_all(parent).ok()?;
    }
    std::fs::write(&tmp_file, text).ok()?;
    let body = match writfold_kb::vocab::load::load_toml(&dir) {
        Some(v) if v.problems().is_empty() => {
            let rendered = writfold_kb::vocab::print::page(&v);
            // Strip namespace prefix from declaration header since `.vocab` sits in `ns/`.
            let unqual = if ns.is_empty() {
                rendered
            } else {
                rendered
                    .replace(&format!("kind {ns}/"), "kind ")
                    .replace(&format!("abstract kind {ns}/"), "abstract kind ")
                    .replace(&format!("relation {ns}/"), "relation ")
                    .replace(&format!("lifecycle {ns}/"), "lifecycle ")
            };
            if writfold_records::vocab::read(&unqual).is_ok() {
                unqual
            } else {
                format!("-- invalid converted vocab\nkind {stem} {{\n")
            }
        }
        _ => format!("-- invalid vocab fixture\nkind {stem} {{\n"),
    };
    Some((dest, body))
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

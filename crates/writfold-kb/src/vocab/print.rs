//! `writfold kb vocab fmt --stdout` (#1761): the whole vocabulary on one
//! page, in the vocabulary language. Kinds (a kind, then the kinds below
//! it), lifecycles and relations, each by name; nothing depends on the
//! order in the TOML files. What the TOML says and the language cannot
//! is a comment, and so is every file that did not read. It reads and
//! writes nothing, and no decision is made here. Tested IO.
use super::load::{Group, Parsed, Vocabulary};
use super::normal::qualified;
use super::print_field::{Above, Refs};
use super::print_words::{clean, name, set, text};
use super::{EachFrom, Kind, LINK_TYPES, Relation, Words};
use crate::emit::{Answer, Output};
use crate::session::Session;
use std::collections::{BTreeMap, BTreeSet};

/// The reference page of the language, what `kb vocab help` prints.
pub const REFERENCE: &str = include_str!("../../../../docs/guide/vocabulary-language.md");

/// The files that read, by name and then by path: two files can declare
/// one name (`x.toml` and `x.toml.toml`), and both are printed.
fn declared<T>(group: &Group<T>) -> Vec<(usize, &Parsed<T>, &T)> {
    let mut out: Vec<_> = (group.files.iter().enumerate())
        .filter_map(|(at, f)| Some((at, f, f.value.as_ref().ok()?)))
        .collect();
    out.sort_by_cached_key(|(_, f, _)| (f.qname(), f.shown.clone()));
    out
}

/// A line for each pair of files that declare one name.
fn twice<T>(group: &Group<T>) -> impl Iterator<Item = String> {
    let all = declared(group);
    let pairs: Vec<String> = (all.windows(2))
        .filter_map(|pair| match pair {
            [(_, a, _), (_, b, _)] if a.qname() == b.qname() => Some(format!(
                "-- declared twice, both below: {} and {}",
                clean(&a.shown),
                clean(&b.shown)
            )),
            _ => None,
        })
        .collect();
    pairs.into_iter()
}

/// The kinds that read, a parent before its subkinds, each with its
/// place among the files.
fn tree(v: &Vocabulary) -> Vec<usize> {
    let files = &v.kinds.files;
    let order: Vec<usize> = (declared(&v.kinds).iter()).map(|(at, _, _)| *at).collect();
    // A parent's name means the first file that declares it.
    let mut named: BTreeMap<String, usize> = BTreeMap::new();
    for &at in &order {
        if let Some(file) = files.get(at) {
            named.entry(file.qname()).or_insert(at);
        }
    }
    let parent = |at: usize| {
        let file = files.get(at)?;
        let kind = file.value.as_ref().ok()?;
        let mut qs: Vec<String> = kind
            .is_a
            .iter()
            .map(|p| qualified(&v.kinds, &file.ns, &p.value))
            .collect();
        qs.sort();
        named.get(qs.first()?).copied()
    };
    let mut below: BTreeMap<Option<usize>, Vec<usize>> = BTreeMap::new();
    for &at in &order {
        below.entry(parent(at)).or_default().push(at);
    }
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    // The roots first; then what only a loop of `is_a` reaches.
    let roots = below.get(&None).into_iter().flatten().copied();
    for root in roots.chain(order.iter().copied()) {
        let mut stack = vec![root];
        while let Some(at) = stack.pop() {
            if !seen.insert(at) {
                continue;
            }
            out.push(at);
            stack.extend(below.get(&Some(at)).into_iter().flatten().rev());
        }
    }
    out
}

/// What the kinds above the kind at `at` require and type.
fn above(v: &Vocabulary, at: usize) -> Above {
    let mut out = Above::default();
    let (chain, _) = v.chain(at);
    for file in chain.iter().skip(1).filter_map(|i| v.kinds.files.get(*i)) {
        let Ok(k) = &file.value else { continue };
        for key in &k.required {
            out.required
                .entry(key.clone())
                .or_insert_with(|| file.qname());
        }
        for f in &k.fields {
            out.typed.insert(f.key.value.clone());
        }
    }
    out
}

fn kinds_of(v: &Vocabulary, ns: &str, words: &Words) -> Vec<String> {
    let one = |k: &String| qualified(&v.kinds, ns, k);
    words.words.iter().map(one).collect()
}

fn refs(v: &Vocabulary, ns: &str, k: &Kind) -> Refs {
    let to = k.fields.iter().filter_map(|f| {
        let to = f.to.as_ref()?;
        Some((f.key.value.clone(), kinds_of(v, ns, to)))
    });
    let mut parents: Vec<String> = k
        .is_a
        .iter()
        .map(|p| qualified(&v.kinds, ns, &p.value))
        .collect();
    parents.sort();
    Refs {
        parents,
        lifecycle: (k.lifecycle.as_ref()).map(|l| qualified(&v.lifecycles, ns, l)),
        to: to.collect(),
    }
}

/// The ends of a relation: its pairs, or the kinds at each end.
fn ends(v: &Vocabulary, ns: &str, r: &Relation) -> String {
    if let Some(pairs) = &r.pairs {
        let one = |k: &str| qualified(&v.kinds, ns, k);
        let all: BTreeSet<(String, String)> =
            (pairs.list.iter()).map(|(a, b)| (one(a), one(b))).collect();
        let all: Vec<String> = all
            .iter()
            .map(|(a, b)| format!("{} -> {}", name(a), name(b)))
            .collect();
        return all.join(", ");
    }
    let end = |side: &Option<Words>| match side {
        Some(w) => set(kinds_of(v, ns, w).iter().map(String::as_str), " | "),
        None => "any".to_owned(),
    };
    format!("{} -> {}", end(&r.from), end(&r.to))
}

fn relation(v: &Vocabulary, file: &Parsed<Relation>, r: &Relation) -> String {
    let described = text(&r.description);
    let mut body = Vec::new();
    if let Some(l) = &r.lifecycle {
        let l = qualified(&v.lifecycles, &file.ns, l);
        body.push(format!("  lifecycle {}", name(&l)));
    }
    if let Some(each) = &r.each_from {
        let count = match each.value {
            EachFrom::One => "one",
            EachFrom::Some => "some",
            EachFrom::AtMostOne => "at most one",
        };
        body.push(format!("  {count} target per source"));
    }
    if let Some(each) = &r.each_to {
        let count = match each.value {
            EachFrom::One => "one",
            EachFrom::Some => "some",
            EachFrom::AtMostOne => "at most one",
        };
        body.push(format!("  {count} source per target"));
    }
    if r.acyclic.is_some() {
        body.push("  acyclic".to_owned());
    }
    let head = format!(
        "relation {}: {} {described}",
        name(&file.qname()),
        ends(v, &file.ns, r)
    );
    match body.is_empty() {
        true => head,
        false => format!("{head} {{\n{}\n}}", body.join("\n")),
    }
}

/// What did not read, before anything that did.
fn unread(v: &Vocabulary) -> Option<String> {
    let mut lines: Vec<String> = (v.problems().iter())
        .map(|p| format!("-- not read: {}", clean(&p.path)))
        .collect();
    if lines.is_empty() {
        return None;
    }
    lines.sort_unstable();
    lines.insert(0, "-- This is not the whole vocabulary.".to_owned());
    Some(lines.join("\n"))
}

/// The built-in relation types no file declares, on lines under 100
/// columns.
fn built_in(v: &Vocabulary) -> Option<String> {
    // Declared, even twice or in a file that did not read, is not built in.
    let files = &v.relations.files;
    let left = (LINK_TYPES.iter()).filter(|t| files.iter().all(|f| f.qname() != **t));
    let left: Vec<&str> = left.copied().collect();
    let mut out = "-- Built in, each from any record to any:".to_owned();
    let mut width = out.len();
    for (at, name) in left.iter().enumerate() {
        let end = if at + 1 == left.len() { '.' } else { ',' };
        let before = if width + name.len() + 2 > 100 {
            "\n--"
        } else {
            ""
        };
        width = if before.is_empty() { width } else { 2 };
        out.push_str(&format!("{before} {name}{end}"));
        width += name.len() + 2;
    }
    (!left.is_empty()).then_some(out)
}

/// Render declarations without the trailing built-in relations comment (for `kb vocab fmt`).
pub(super) fn document_only(v: &Vocabulary) -> String {
    let mut blocks = render_decls(v);
    if blocks.is_empty() {
        return String::new();
    }
    let mut out = blocks.join("\n\n");
    out.push('\n');
    blocks.clear();
    out
}

fn render_decls(v: &Vocabulary) -> Vec<String> {
    let mut blocks: Vec<String> = Vec::new();
    for at in tree(v) {
        let Some(file) = v.kinds.files.get(at) else {
            continue;
        };
        let Ok(k) = &file.value else { continue };
        let refs = refs(v, &file.ns, k);
        blocks.push(super::print_field::kind(
            &file.qname(),
            k,
            &refs,
            &above(v, at),
        ));
    }
    for (_, file, life) in declared(&v.lifecycles) {
        blocks.push(super::print_life::lifecycle(&file.qname(), life));
    }
    for (_, file, r) in declared(&v.relations) {
        blocks.push(relation(v, file, r));
    }
    for (_, file, rule) in declared(&v.rules) {
        let desc = if rule.description.is_empty() {
            String::new()
        } else {
            format!(" {}", text(&rule.description))
        };
        let f = writfold_records::vocab::fmt::fmt_formula(&rule.formula, 0, false);
        blocks.push(format!("rule {}{desc} {{\n  {f}\n}}", name(&file.qname())));
    }
    blocks
}

/// The page: the same bytes for the same declarations.
pub fn page(v: &Vocabulary) -> String {
    let mut blocks: Vec<String> = unread(v).into_iter().collect();
    let same: Vec<String> = twice(&v.kinds)
        .chain(twice(&v.lifecycles))
        .chain(twice(&v.relations))
        .collect();
    blocks.extend((!same.is_empty()).then(|| same.join("\n")));
    blocks.extend(render_decls(v));
    blocks.extend(built_in(v));
    let mut out = blocks.join("\n\n");
    out.push('\n');
    out
}

/// The page as `--json` has it, under `vocabulary`; without a vocabulary,
/// the answer every `vocab` verb gives.
pub fn answer(session: &Session<'_>) -> Answer {
    let Some(v) = session.vocabulary() else {
        return super::check::none();
    };
    let mut answer = Answer {
        document: Some(("page", serde_json::Value::String(page(v)))),
        partial: !v.problems().is_empty(),
        ..Answer::default()
    };
    if answer.partial {
        answer.report = Some(v.report());
        answer.flagged = true;
    }
    answer
}

/// The page itself as a command's output, without rows or a trailer, so
/// that it can be read as the file it looks like; `None` without a
/// vocabulary. Exit 3 when a file did not read.
pub fn raw(session: &Session<'_>) -> Option<Output> {
    let v = session.vocabulary()?;
    let partial = !v.problems().is_empty();
    Some(Output {
        text: page(v),
        exit: if partial { 3 } else { 0 },
        report: partial.then(|| v.report()),
        shown: None,
        drawn: None,
    })
}

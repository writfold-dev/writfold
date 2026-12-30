//! The normal form of the vocabulary (#296): `kb vocab --json` prints it
//! under the envelope key `vocabulary`, schema `writfold-vocabulary/1`
//! (`docs/writfold/vocabulary-grammar.md`, "The normal form"). One derived
//! document: every name qualified, each kind with its chain and each
//! inherited key marked with the kind it comes from, a `def` digest per
//! declaration, and `whole` and `unread` saying what was not read. It
//! depends on the declarations alone (no instance counts), is never read
//! back as a source, and makes no decision. Tested IO.
use super::LINK_TYPES;
use super::builtin::{BUILTIN_KINDS, BuiltinKind};
use super::load::{Group, Parsed, Vocabulary};
use super::names::Found;
use super::normal_life::lifecycle;
use super::{Allowed, FieldDecl, Kind, Relation, Words};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// The schema name of the document.
pub const SCHEMA: &str = "writfold-vocabulary/1";

/// Canonical identity of a vocabulary derived from its normal-form meaning
/// (independent of file split, TOML vs `.vocab` syntax, comments, and order, #1815).
pub(super) fn meaning_identity(v: &Vocabulary) -> String {
    let mut kinds: Vec<Value> = (0..v.kinds.files.len())
        .filter_map(|at| kind_meaning(v, at))
        .collect();
    kinds.sort_by_key(|e| e["name"].as_str().unwrap_or("").to_owned());
    let mut rels: Vec<Value> = v
        .relations
        .files
        .iter()
        .filter_map(|f| f.value.as_ref().ok().map(|r| relation(v, f, r)))
        .collect();
    rels.sort_by_key(|e| e["name"].as_str().unwrap_or("").to_owned());
    let mut lifes: Vec<Value> = v.lifecycles.files.iter().filter_map(lifecycle).collect();
    lifes.sort_by_key(|e| e["name"].as_str().unwrap_or("").to_owned());
    let mut rules: Vec<Value> = v
        .rules
        .files
        .iter()
        .filter_map(|f| f.value.as_ref().ok().map(|r| rule_entry(f, r)))
        .collect();
    rules.sort_by_key(|e| e["name"].as_str().unwrap_or("").to_owned());
    let payload = json!({
        "kinds": kinds,
        "relations": rels,
        "lifecycles": lifes,
        "rules": rules,
        "unread": unread(v),
    });
    let mut text = String::new();
    canonical(&payload, &mut text);
    crate::hex::hex(&Sha256::digest(text.as_bytes()))
}

fn kind_meaning(v: &Vocabulary, at: usize) -> Option<Value> {
    let mut entry = kind(v, at)?;
    if let Some(map) = entry.as_object_mut() {
        map.remove("at");
    }
    Some(entry)
}

fn rule_entry(file: &Parsed<super::RuleDecl>, r: &super::RuleDecl) -> Value {
    let mut entry = json!({
        "name": file.qname(),
        "description": r.description,
        "formula": writfold_records::vocab::meaning::meaning_formula(&r.formula),
    });
    entry["def"] = json!(def(&entry));
    entry
}

/// The vocabulary as its normal form.
pub fn document(v: &Vocabulary) -> Value {
    let mut spaces: Vec<&str> = Vec::new();
    spaces.extend(v.kinds.files.iter().map(|f| f.ns.as_str()));
    spaces.extend(v.relations.files.iter().map(|f| f.ns.as_str()));
    spaces.extend(v.lifecycles.files.iter().map(|f| f.ns.as_str()));
    spaces.extend(v.rules.files.iter().map(|f| f.ns.as_str()));
    spaces.retain(|ns| !ns.is_empty());
    spaces.sort_unstable();
    spaces.dedup();
    let whole = v.kinds.whole() && v.relations.whole() && v.lifecycles.whole() && v.rules.whole();
    let mut kinds: Vec<Value> = (0..v.kinds.files.len())
        .filter_map(|at| kind(v, at))
        .collect();
    for b in BUILTIN_KINDS
        .iter()
        .filter(|b| v.kinds.get(b.name).is_none())
    {
        kinds.push(builtin_kind(b));
    }
    let mut doc = json!({
        "schema": SCHEMA,
        "identity": v.identity(),
        "whole": whole,
        "namespaces": spaces,
        "kinds": by_name(kinds),
        "relations": by_name(relations(v)),
        "lifecycles": by_name(v.lifecycles.files.iter().filter_map(lifecycle).collect()),
        "unread": unread(v),
    });
    if v.rules.found() {
        let rules: Vec<Value> = v
            .rules
            .files
            .iter()
            .filter_map(|f| f.value.as_ref().ok().map(|r| rule_entry(f, r)))
            .collect();
        doc["rules"] = Value::Array(by_name(rules));
    }
    doc
}

/// The lists are sorted by the name of the entry.
fn by_name(mut list: Vec<Value>) -> Vec<Value> {
    list.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    list
}

/// `name` as the declaration in `group` it finds from namespace `from`,
/// qualified; as written when it finds none or more than one.
pub(super) fn qualified<T>(group: &Group<T>, from: &str, name: &str) -> String {
    match group.find(from, name) {
        Found::One(at) => group
            .files
            .get(at)
            .map_or_else(|| name.to_owned(), Parsed::qname),
        _ => name.to_owned(),
    }
}

/// 16 hex digits of SHA-256 over the canonical JSON of an entry. A
/// lifecycle's empty `invariants` is left out, so one with no
/// `[invariants]` keeps the pin it had before the list was printed.
pub(super) fn def(entry: &Value) -> String {
    let mut text = String::new();
    let empty = |v: &Value| v.as_array().is_some_and(Vec::is_empty);
    match entry.as_object() {
        Some(map) if map.get("invariants").is_some_and(empty) => {
            let mut map = map.clone();
            map.remove("invariants");
            canonical(&Value::Object(map), &mut text);
        }
        _ => canonical(entry, &mut text),
    }
    crate::hex::hex(&Sha256::digest(text.as_bytes()))
        .chars()
        .take(16)
        .collect()
}

/// Compact JSON with the keys of every object in sorted order.
fn canonical(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                if let Some(item) = map.get(key) {
                    canonical(item, out);
                }
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canonical(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

fn field(f: &FieldDecl, from: &str, (kinds, ns): (&Group<Kind>, &str)) -> Value {
    let allowed = f.allowed.as_ref().map(|list| {
        let one = |a: &crate::defs::Spanned<Allowed>| match &a.value {
            Allowed::Text(t) => json!(t),
            Allowed::Int(n) => json!(n),
        };
        list.iter().map(one).collect::<Vec<_>>()
    });
    let mut out = json!({"key": f.key.value, "type": f.ty.value.word(),
           "minimum": f.minimum.as_ref().map(|n| n.value),
           "maximum": f.maximum.as_ref().map(|n| n.value),
           "enum": allowed, "from": from});
    // Written only when declared, so that a vocabulary without them keeps
    // its digests (#939).
    if let Some(form) = &f.format {
        out["format"] = json!(form.value.word());
    }
    if f.nullable.is_some() {
        out["nullable"] = json!(true);
    }
    if let Some(items) = &f.items {
        out["items"] = json!(items.value.word());
    }
    if f.to.is_some() {
        out["to"] = ends(kinds, ns, &f.to);
    }
    if let Some(via) = &f.via {
        out["via"] = json!(via.value);
    }
    out
}

/// How a kind's ancestor graph ends: `whole`, `cycle` (some reached kind
/// leads back to itself) or `unread` (a parent that is missing, ambiguous or
/// unread).
fn chain_word(v: &Vocabulary, at: usize, whole: bool) -> &'static str {
    match (whole, v.has_cycle_at(at)) {
        (true, _) => "whole",
        (false, true) => "cycle",
        (false, false) => "unread",
    }
}

fn kind(v: &Vocabulary, at: usize) -> Option<Value> {
    let file = v.kinds.files.get(at)?;
    let own: &Kind = file.value.as_ref().ok()?;
    let (chain, whole) = v.chain(at);
    let (mut required, mut fields) = (Vec::new(), Vec::new());
    let mut life_froms: Vec<(String, String)> = Vec::new();
    for above in chain.iter().filter_map(|i| v.kinds.files.get(*i)) {
        let Ok(k) = &above.value else { continue };
        let from = above.qname();
        required.extend(
            k.required
                .iter()
                .map(|key| json!({"key": key, "from": from})),
        );
        fields.extend((k.fields.iter()).map(|f| field(f, &from, (&v.kinds, &above.ns))));
        if let Some(name) = &k.lifecycle {
            let qname = qualified(&v.lifecycles, &above.ns, name);
            life_froms.push((qname, from));
        }
    }
    let life = life_froms.first().map(|(name, first_from)| {
        if life_froms.len() == 1 {
            json!({"name": name, "from": first_from})
        } else {
            let stated_by: Vec<&str> = life_froms.iter().map(|(_, f)| f.as_str()).collect();
            json!({"name": name, "from": first_from, "stated_by": stated_by})
        }
    });
    let ancestors = whole.then(|| {
        let names = chain.iter().skip(1).filter_map(|i| v.kinds.files.get(*i));
        names.map(Parsed::qname).collect::<Vec<_>>()
    });
    let mut parents: Vec<String> = own
        .is_a
        .iter()
        .map(|p| qualified(&v.kinds, &file.ns, &p.value))
        .collect();
    parents.sort();
    let is_a = match parents.len() {
        0 => Value::Null,
        1 => json!(parents[0]),
        _ => json!(parents),
    };
    let mut entry = json!({
        "name": file.qname(), "short": file.stem, "namespace": file.ns,
        "description": own.description, "is_a": is_a,
        "chain": chain_word(v, at, whole), "ancestors": ancestors,
        "lifecycle": life, "required": required, "fields": fields,
    });
    if own.is_abstract {
        entry["abstract"] = json!(true);
    }
    entry["def"] = json!(def(&entry));
    entry["at"] = json!({"path": own.at.path, "line": own.at.line});
    Some(entry)
}

fn builtin_kind(b: &BuiltinKind) -> Value {
    let required: Vec<Value> = b
        .fields
        .iter()
        .filter(|f| f.required)
        .map(|f| json!({"key": f.key, "from": b.name}))
        .collect();
    let fields: Vec<Value> = b
        .fields
        .iter()
        .map(|f| {
            let allowed = (!f.allowed.is_empty())
                .then(|| f.allowed.iter().map(|w| json!(w)).collect::<Vec<_>>());
            let mut out = json!({
                "key": f.key, "type": f.ty.word(),
                "minimum": Value::Null, "maximum": Value::Null,
                "enum": allowed, "from": b.name,
            });
            if let Some(form) = f.format {
                out["format"] = json!(form.word());
            }
            out
        })
        .collect();
    let life = b
        .lifecycle
        .map(|name| json!({"name": name, "from": b.name}));
    let mut entry = json!({
        "name": b.name, "short": b.name, "namespace": "",
        "builtin": true,
        "description": b.description, "is_a": Value::Null,
        "chain": "whole", "ancestors": [],
        "lifecycle": life, "states": b.states, "relations": b.relations,
        "required": required, "fields": fields,
    });
    entry["def"] = json!(def(&entry));
    entry["at"] = json!({"path": "<built-in>", "line": 0});
    entry
}

fn ends(kinds: &Group<Kind>, ns: &str, side: &Option<Words>) -> Value {
    match side {
        Some(w) => {
            json!(
                w.words
                    .iter()
                    .map(|k| qualified(kinds, ns, k))
                    .collect::<Vec<_>>()
            )
        }
        None => Value::Null,
    }
}

fn relation(v: &Vocabulary, file: &Parsed<Relation>, r: &Relation) -> Value {
    let life = (r.lifecycle.as_ref()).map(|l| qualified(&v.lifecycles, &file.ns, l));
    let mut entry = json!({
        "name": file.qname(), "builtin": false,
        "each_from": r.each_from.as_ref().map(|e| e.value.word()), "lifecycle": life,
    });
    if let Some(each_to) = &r.each_to {
        entry["each_to"] = json!(each_to.value.word());
    }
    if r.acyclic.is_some() {
        entry["acyclic"] = json!(true);
    }
    // A relation with `pairs` has no `from` or `to` of its own (#941).
    match &r.pairs {
        Some(pairs) => {
            let one = |k: &String| qualified(&v.kinds, &file.ns, k);
            let list = pairs.list.iter();
            entry["pairs"] = list
                .map(|(a, b)| json!({"from": one(a), "to": one(b)}))
                .collect();
        }
        None => {
            entry["from"] = ends(&v.kinds, &file.ns, &r.from);
            entry["to"] = ends(&v.kinds, &file.ns, &r.to);
        }
    }
    entry["def"] = json!(def(&entry));
    entry
}

fn relations(v: &Vocabulary) -> Vec<Value> {
    let mut out = Vec::new();
    for file in &v.relations.files {
        if let Ok(r) = &file.value {
            out.push(relation(v, file, r));
        }
    }
    for ty in LINK_TYPES.iter().filter(|t| v.relations.get(t).is_none()) {
        let mut entry = json!({"name": ty, "builtin": true, "from": null, "to": null,
                               "each_from": null, "lifecycle": null});
        entry["def"] = json!(def(&entry));
        out.push(entry);
    }
    out
}

/// The files that did not read, by path, each with its first error code.
fn unread(v: &Vocabulary) -> Vec<Value> {
    let mut out: Vec<(String, &str)> = Vec::new();
    for problem in v.problems() {
        let first = problem.report.diagnostics.iter().find(|d| d.is_error());
        let code = first.map_or("file.unreadable", |d| d.code);
        out.push((problem.path.clone(), code));
    }
    out.sort();
    out.into_iter()
        .map(|(path, code)| json!({"path": path, "code": code}))
        .collect()
}

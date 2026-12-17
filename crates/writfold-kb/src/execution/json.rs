//! The normal form, `writfold-execution-view/1`: one JSON object.
//!
//! ```text
//! {"schema": "writfold-execution-view/1",
//!  "snapshot": {"digest": "sha256:…", "run": RUN|null,
//!               "roots": [{"scope", "root", "read"}]},
//!  "nodes": [{"id", "kind", "root", "path", "revision", "contract"?, "state"?, "judgment"?}],
//!  "edges": [{"from", "rel", "to", "target", "source", "class",
//!             "standing"?, "revision"?}],
//!  "remainder": [{"scope", "what", "why"}],
//!  "scopes": [{"scope", "whole", "left"}]}
//! ```
//!
//! Every list is sorted, so the same inputs print the same bytes. The
//! snapshot digest covers the roots and each node's identity and revision.
//! The remainder names each root not read and each edge that did not
//! resolve, as well as what [`super::View::left`] holds.
//! Rendering only. Tested.
use super::{SCHEMA, SCOPES, View};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

/// The snapshot's content identity.
pub fn digest(v: &View) -> String {
    let mut h = Sha256::new();
    for r in &v.roots {
        h.update(format!("root {} {} {}\n", r.scope, r.root, r.read.word()));
    }
    for n in &v.nodes {
        let revision = n.revision.as_deref().unwrap_or("-");
        h.update(format!("node {} {revision}\n", n.id));
        if let Some(contract) = n.contract {
            h.update(format!("contract {}\n", contract.digest()));
        }
    }
    format!("sha256:{}", crate::index::hex(&h.finalize()))
}

fn put(map: &mut Map<String, Value>, key: &str, value: Option<&String>) {
    if let Some(value) = value {
        map.insert(key.into(), json!(value));
    }
}

fn nodes(v: &View) -> Vec<Value> {
    (v.nodes.iter())
        .map(|n| {
            let mut m = Map::new();
            m.insert("id".into(), json!(n.id));
            m.insert("kind".into(), json!(n.kind));
            m.insert("root".into(), json!(n.root));
            m.insert("path".into(), json!(n.path));
            m.insert("revision".into(), json!(n.revision));
            if let Some(contract) = n.contract {
                use crate::agents::contract::Contract;
                m.insert(
                    "contract".into(),
                    json!({
                        "name": Contract::NAME, "definition": contract.digest(),
                        "validator": Contract::VALIDATOR, "adapter": Contract::ADAPTER,
                        "declared_effect": Contract::EFFECT,
                    }),
                );
            }
            put(&mut m, "state", n.state.as_ref());
            if !n.judgment.is_empty() {
                let pairs = n.judgment.iter().map(|(k, w)| json!([k, w]));
                m.insert("judgment".into(), Value::Array(pairs.collect()));
            }
            Value::Object(m)
        })
        .collect()
}

fn edges(v: &View) -> Vec<Value> {
    (v.edges.iter())
        .map(|e| {
            let mut m = Map::new();
            m.insert("from".into(), json!(e.from));
            m.insert("rel".into(), json!(e.rel));
            m.insert("to".into(), json!(e.to));
            m.insert("target".into(), json!(e.target.word()));
            m.insert("source".into(), json!(e.source));
            m.insert("class".into(), json!(e.class.word()));
            put(&mut m, "standing", e.standing.as_ref());
            put(&mut m, "revision", e.revision.as_ref());
            Value::Object(m)
        })
        .collect()
}

fn remainder(v: &View) -> Vec<Value> {
    let roots = (v.roots.iter()).filter(|r| r.read != super::Read::Read);
    let roots = roots.map(|r| json!({"scope": r.scope, "what": r.root, "why": r.read.word()}));
    let open = (v.edges.iter()).filter(|e| e.target != super::Target::Resolved);
    let open = open.map(|e| {
        let what = format!("{} {} {}", e.from, e.rel, e.to);
        json!({"scope": e.scope(), "what": what, "why": e.target.word()})
    });
    let left = (v.left.iter()).map(|l| json!({"scope": l.scope, "what": l.what, "why": l.why}));
    roots.chain(open).chain(left).collect()
}

/// The view as its normal form.
pub fn to_json(v: &View) -> Value {
    let roots: Vec<Value> = (v.roots.iter())
        .map(|r| json!({"scope": r.scope, "root": r.root, "read": r.read.word()}))
        .collect();
    let scopes: Vec<Value> = (SCOPES.iter())
        .map(|s| {
            let left = writfold_core::account::remainder(&v.members(s));
            json!({"scope": s, "whole": v.whole(s), "left": left})
        })
        .collect();
    json!({
        "schema": SCHEMA,
        "snapshot": {"digest": digest(v), "run": v.run, "roots": roots},
        "nodes": nodes(v),
        "edges": edges(v),
        "remainder": remainder(v),
        "scopes": scopes,
    })
}

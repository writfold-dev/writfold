//! The test-only reader of the normal form (#296): the declarations as
//! `proofs/Calculus/Ontology.lean` keeps them (`KindDecl`, `RelationDecl`,
//! `LifeDecl`, `FieldDecl`), rebuilt from the loaded vocabulary and, apart,
//! from the printed JSON. The two must be equal. Lists that are sets are
//! sorted on both sides; states and enum words keep their order.
use serde_json::Value;
use writfold_kb::vocab::decl_invariants::Form;
use writfold_kb::vocab::names::Found;
use writfold_kb::vocab::{Vocabulary, load::Group};

type Edge = (String, String);
/// An invariant: its form, its ends and its `via`.
type Inv = (String, String, Option<String>, Option<String>);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldCore {
    pub key: String,
    pub ty: String,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub words: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KindCore {
    pub name: String,
    pub parent: Option<String>,
    pub lifecycle: Option<String>,
    pub required: Vec<String>,
    pub fields: Vec<FieldCore>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationCore {
    pub name: String,
    pub src: Option<Vec<String>>,
    pub dst: Option<Vec<String>>,
    pub each: Option<String>,
    pub lifecycle: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LifeCore {
    pub name: String,
    pub states: Vec<String>,
    pub finals: Vec<String>,
    pub edges: Vec<Edge>,
    pub past: Vec<Edge>,
    pub needs: Vec<(Edge, Vec<String>)>,
    pub invariants: Vec<Inv>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Core {
    pub kinds: Vec<KindCore>,
    pub relations: Vec<RelationCore>,
    pub lifecycles: Vec<LifeCore>,
}

/// A reference written in namespace `ns`, qualified when it finds one.
fn q<T>(group: &Group<T>, ns: &str, name: &str) -> String {
    match group.find(ns, name) {
        Found::One(at) => group.files[at].qname(),
        _ => name.to_owned(),
    }
}

/// What the loaded declarations say, in the qualified names.
pub fn of_vocabulary(v: &Vocabulary) -> Core {
    let mut core = Core {
        kinds: Vec::new(),
        relations: Vec::new(),
        lifecycles: Vec::new(),
    };
    for file in &v.kinds.files {
        let Ok(k) = &file.value else { continue };
        let fields = k.fields.iter().map(|f| FieldCore {
            key: f.key.value.clone(),
            ty: f.ty.value.word().to_owned(),
            min: f.minimum.as_ref().map(|n| n.value),
            max: f.maximum.as_ref().map(|n| n.value),
            words: (f.allowed.iter().flatten())
                .map(|a| a.value.shown().trim_matches('"').to_owned())
                .collect(),
        });
        core.kinds.push(KindCore {
            name: file.qname(),
            parent: (k.is_a.first()).map(|p| q(&v.kinds, &file.ns, &p.value)),
            lifecycle: (k.lifecycle.as_ref()).map(|l| q(&v.lifecycles, &file.ns, l)),
            required: k.required.clone(),
            fields: fields.collect(),
        });
    }
    for file in &v.relations.files {
        let Ok(r) = &file.value else { continue };
        let end = |w: &Option<writfold_kb::vocab::Words>| {
            (w.as_ref()).map(|w| w.words.iter().map(|k| q(&v.kinds, &file.ns, k)).collect())
        };
        core.relations.push(RelationCore {
            name: file.qname(),
            src: end(&r.from),
            dst: end(&r.to),
            each: (r.each_from.as_ref()).map(|e| e.value.word().to_owned()),
            lifecycle: (r.lifecycle.as_ref()).map(|l| q(&v.lifecycles, &file.ns, l)),
        });
    }
    for file in &v.lifecycles.files {
        let Ok(l) = &file.value else { continue };
        let needs = l.needs.iter().filter(|n| !n.gates.is_empty());
        core.lifecycles.push(LifeCore {
            name: file.qname(),
            states: l.states.clone(),
            finals: l.finals.clone(),
            edges: l.edges.clone(),
            past: l.past.clone(),
            needs: needs.map(|n| (n.edge.clone(), n.gates.clone())).collect(),
            invariants: l.invariants.iter().map(|i| inv(&i.form)).collect(),
        });
    }
    sorted(core)
}

fn inv(form: &Form) -> Inv {
    let s = |w: &str| w.to_owned();
    match form {
        Form::Never(a, b) => (s("never"), s(a), Some(s(b)), None),
        Form::ReachesFinal(a) => (
            s("reaches_final"),
            s(a.as_deref().unwrap_or("*")),
            None,
            None,
        ),
        Form::Through(a, b, z) => (s("through"), s(a), Some(s(b)), Some(s(z))),
    }
}

fn sorted(mut core: Core) -> Core {
    core.kinds.sort_by(|a, b| a.name.cmp(&b.name));
    core.relations.sort_by(|a, b| a.name.cmp(&b.name));
    core.lifecycles.sort_by(|a, b| a.name.cmp(&b.name));
    for l in &mut core.lifecycles {
        l.finals.sort();
        l.edges.sort();
        l.past.sort();
        l.needs.sort();
        l.invariants.sort();
    }
    core
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

fn words(v: &Value) -> Option<Vec<String>> {
    v.as_array().map(|a| a.iter().map(text).collect())
}

fn kind(k: &Value) -> KindCore {
    let name = text(&k["name"]);
    let own = |list: &Value| -> Vec<Value> {
        let all = list.as_array().cloned().unwrap_or_default();
        all.into_iter()
            .filter(|e| text(&e["from"]) == name)
            .collect()
    };
    let fields = own(&k["fields"]).into_iter().map(|f| FieldCore {
        key: text(&f["key"]),
        ty: text(&f["type"]),
        min: f["minimum"].as_i64(),
        max: f["maximum"].as_i64(),
        words: (f["enum"].as_array().into_iter().flatten())
            .map(|w| w.as_str().map_or_else(|| w.to_string(), str::to_owned))
            .collect(),
    });
    let life = &k["lifecycle"];
    KindCore {
        parent: k["is_a"].as_str().map(str::to_owned),
        lifecycle: (text(&life["from"]) == name).then(|| text(&life["name"])),
        required: own(&k["required"])
            .iter()
            .map(|r| text(&r["key"]))
            .collect(),
        fields: fields.collect(),
        name,
    }
}

fn edges(l: &Value, ways: [&str; 2]) -> Vec<Edge> {
    let all = l["edges"].as_array().cloned().unwrap_or_default();
    let taken = all
        .iter()
        .filter(|e| ways.contains(&text(&e["way"]).as_str()));
    taken.map(|e| (text(&e["from"]), text(&e["to"]))).collect()
}

fn life(l: &Value) -> LifeCore {
    let states = l["states"].as_array().cloned().unwrap_or_default();
    let all = l["edges"].as_array().cloned().unwrap_or_default();
    let needs = all.iter().filter_map(|e| {
        let gates = words(&e["needs"]).filter(|g| !g.is_empty())?;
        Some(((text(&e["from"]), text(&e["to"])), gates))
    });
    LifeCore {
        name: text(&l["name"]),
        states: states.iter().map(|s| text(&s["state"])).collect(),
        finals: (states.iter())
            .filter(|s| s["final"] == true)
            .map(|s| text(&s["state"]))
            .collect(),
        edges: edges(l, ["clean", "either"]),
        past: edges(l, ["past", "either"]),
        needs: needs.collect(),
        invariants: (l["invariants"].as_array().into_iter().flatten())
            .map(|i| {
                let opt = |v: &Value| v.as_str().map(str::to_owned);
                (
                    text(&i["form"]),
                    text(&i["from"]),
                    opt(&i["to"]),
                    opt(&i["via"]),
                )
            })
            .collect(),
    }
}

/// What the printed document says: a reader of the JSON alone.
pub fn of_json(doc: &Value) -> Core {
    let list = |key: &str| doc[key].as_array().cloned().unwrap_or_default();
    let kinds: Vec<Value> = list("kinds")
        .into_iter()
        .filter(|k| k["builtin"] != true)
        .collect();
    let relations = list("relations")
        .into_iter()
        .filter(|r| r["builtin"] == false);
    sorted(Core {
        kinds: kinds.iter().map(kind).collect(),
        relations: relations
            .map(|r| RelationCore {
                name: text(&r["name"]),
                src: words(&r["from"]),
                dst: words(&r["to"]),
                each: r["each_from"].as_str().map(str::to_owned),
                lifecycle: r["lifecycle"].as_str().map(str::to_owned),
            })
            .collect(),
        lifecycles: list("lifecycles").iter().map(life).collect(),
    })
}

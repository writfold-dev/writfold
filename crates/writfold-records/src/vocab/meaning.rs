//! Canonical meaning of a `.vocab` module (step 6 of `#1815`): drops parens,
//! normalizes operator symbols to words, sorts sets/parents/members/declarations,
//! preserves formula operand order, enum value order, and `starts` state.
use super::ast::*;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// Canonical JSON representation of a `.vocab` module's meaning.
pub fn meaning(module: &Module) -> Value {
    let mut decls: Vec<Value> = module.decls.iter().map(meaning_decl).collect();
    decls.sort_by_key(canonical_json);
    Value::Array(decls)
}

/// SHA-256 hex digest of `meaning(module)`.
pub fn meaning_digest(module: &Module) -> String {
    let text = canonical_json(&meaning(module));
    crate::hex::hex(&Sha256::digest(text.as_bytes()))
}

pub(crate) fn canonical_json(v: &Value) -> String {
    let mut out = String::new();
    write_canonical(v, &mut out);
    out
}

fn write_canonical(v: &Value, out: &mut String) {
    match v {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, k) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(k.clone()).to_string());
                out.push(':');
                if let Some(val) = map.get(k) {
                    write_canonical(val, out);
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
                write_canonical(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

fn sorted_names(names: &[NameTok]) -> Vec<String> {
    let mut out: Vec<String> = names.iter().map(|n| n.value.clone()).collect();
    out.sort();
    out.dedup();
    out
}

fn meaning_decl(decl: &Decl) -> Value {
    match decl {
        Decl::Kind(k) => {
            let mut members: Vec<Value> = k.members.iter().map(meaning_member).collect();
            members.sort_by_key(canonical_json);
            json!({
                "decl": "kind",
                "abstract": k.is_abstract,
                "name": k.name.value,
                "parents": sorted_names(&k.parents),
                "description": k.description.as_ref().map(|(d, _)| d.as_str()),
                "members": members,
            })
        }
        Decl::ExtendKind(e) => {
            let mut members: Vec<Value> = e.members.iter().map(meaning_member).collect();
            members.sort_by_key(canonical_json);
            json!({
                "decl": "extend-kind",
                "name": e.name.value,
                "members": members,
            })
        }
        Decl::Relation(r) => {
            let mut pairs: Vec<Value> = r
                .pairs
                .iter()
                .map(|p| json!({"from": sorted_names(&p.from), "to": sorted_names(&p.to)}))
                .collect();
            pairs.sort_by_key(canonical_json);
            let mut props: Vec<Value> = r.props.iter().map(meaning_rel_prop).collect();
            props.sort_by_key(canonical_json);
            json!({
                "decl": "relation",
                "name": r.name.value,
                "pairs": pairs,
                "description": r.description.as_ref().map(|(d, _)| d.as_str()),
                "props": props,
            })
        }
        Decl::Lifecycle(l) => {
            let mut items: Vec<Value> = l.items.iter().map(meaning_life_item).collect();
            items.sort_by_key(canonical_json);
            json!({
                "decl": "lifecycle",
                "name": l.name.value,
                "starts": l.starts.as_ref().map(|s| s.value.as_str()),
                "items": items,
            })
        }
        Decl::Rule(r) => json!({
            "decl": "rule",
            "name": r.name.value,
            "description": r.description.as_ref().map(|(d, _)| d.as_str()),
            "formula": meaning_formula(&r.formula),
        }),
    }
}

fn meaning_member(m: &Member) -> Value {
    match m {
        Member::Lifecycle { name, .. } => json!({"m": "lifecycle", "name": name.value}),
        Member::Required { name, .. } => json!({"m": "required", "name": name.value}),
        Member::Field {
            name,
            optional,
            ty,
            via,
            ..
        } => json!({
            "m": "field",
            "name": name.value,
            "optional": optional,
            "type": meaning_type(ty),
            "via": via.as_ref().map(|v| v.value.as_str()),
        }),
    }
}

fn meaning_type(ty: &TypeExpr) -> Value {
    match ty {
        // Keep enum literal order as a scale; normalize kind/null alt ordering only where unordered.
        TypeExpr::Alts(alts) => json!({"alts": alts.iter().map(meaning_alt).collect::<Vec<_>>()}),
        TypeExpr::List { elem, nullable, .. } => {
            let items: Vec<Value> = match elem {
                ListElem::Single(a) => vec![meaning_alt(a)],
                ListElem::Group(alts) => alts.iter().map(meaning_alt).collect(),
            };
            json!({"list": items, "nullable": nullable})
        }
    }
}

fn meaning_alt(alt: &Alt) -> Value {
    match alt {
        Alt::TextLit(t, _) => json!({"text_lit": t}),
        Alt::IntLit(n, _) => json!({"int_lit": n}),
        Alt::Text { format, .. } => {
            json!({"text": format.as_ref().map(|f| f.value.as_str())})
        }
        Alt::Int { min, max, .. } => json!({"int": [min, max]}),
        Alt::Bool(_) => json!("bool"),
        Alt::Null(_) => json!("null"),
        Alt::Any(_) => json!("any"),
        Alt::Ref(_) => json!("ref"),
        Alt::Kind(n) => json!({"kind": n.value}),
    }
}

fn meaning_rel_prop(p: &RelProp) -> Value {
    match p {
        RelProp::Acyclic(_) => json!("acyclic"),
        RelProp::Lifecycle(l, _) => json!({"lifecycle": l.value}),
        RelProp::Count { count, dir, .. } => {
            let c = match count {
                CountWord::One => "one",
                CountWord::Some => "some",
                CountWord::AtMostOne => "at-most-one",
            };
            let d = match dir {
                CountDir::TargetPerSource => "target-per-source",
                CountDir::SourcePerTarget => "source-per-target",
            };
            json!({"count": c, "dir": d})
        }
    }
}

fn meaning_life_item(item: &LifeItem) -> Value {
    match item {
        LifeItem::Change {
            from,
            to,
            after_the_fact,
            needs_gates,
            ..
        } => json!({
            "change": [from.value, to.value],
            "after_the_fact": after_the_fact,
            "needs": sorted_names(needs_gates),
        }),
        LifeItem::State(ns, _) => json!({"state": sorted_names(ns)}),
        LifeItem::Final(ns, _) => json!({"final": sorted_names(ns)}),
        LifeItem::Never { from, to, .. } => json!({"never": [from.value, to.value]}),
        LifeItem::Through { via, from, to, .. } => {
            json!({"through": [via.value, from.value, to.value]})
        }
        LifeItem::AllReachFinal(_) => json!("all-reach-final"),
        LifeItem::ReachFinalFrom(ns, _) => json!({"reach_final_from": sorted_names(ns)}),
    }
}

/// Formula meaning: strips parentheses and normalizes operator symbols to words,
/// preserving exact operand order (never sorts sides of `implies`, `=`, etc.).
pub fn meaning_formula(f: &Formula) -> Value {
    match f {
        Formula::Paren { inner, .. } => meaning_formula(inner),
        Formula::Bin {
            op, left, right, ..
        } => {
            let w = match op {
                BinOp::Or => "or",
                BinOp::Iff => "iff",
                BinOp::Implies => "implies",
                BinOp::And => "and",
            };
            json!([w, meaning_formula(left), meaning_formula(right)])
        }
        Formula::Not { inner, .. } => json!(["not", meaning_formula(inner)]),
        Formula::Quant {
            kind, vars, body, ..
        } => {
            let kw = match kind {
                QuantKind::All => "all",
                QuantKind::Some => "some",
                QuantKind::No => "no",
                QuantKind::Lone => "lone",
                QuantKind::One => "one",
            };
            let vs: Vec<Value> = vars
                .iter()
                .map(|v| {
                    let ns: Vec<&str> = v.names.iter().map(|n| n.value.as_str()).collect();
                    json!({"disj": v.disj, "names": ns, "set": meaning_set(&v.set)})
                })
                .collect();
            json!([kw, vs, meaning_formula(body)])
        }
        Formula::SetTest { kind, set, .. } => {
            let kw = match kind {
                SetQuant::Some => "some",
                SetQuant::No => "no",
                SetQuant::Lone => "lone",
                SetQuant::One => "one",
            };
            json!(["set", kw, meaning_set(set)])
        }
        Formula::In {
            negated,
            left,
            right,
            ..
        } => json!([
            if *negated { "not-in" } else { "in" },
            meaning_operand(left),
            meaning_set(right)
        ]),
        Formula::Cmp {
            op, left, right, ..
        } => {
            let sym = match op {
                CmpOp::Eq => "=",
                CmpOp::Ne => "!=",
                CmpOp::Lt => "<",
                CmpOp::Le => "<=",
                CmpOp::Gt => ">",
                CmpOp::Ge => ">=",
            };
            json!([sym, meaning_operand(left), meaning_operand(right)])
        }
    }
}

fn meaning_operand(op: &Operand) -> Value {
    match op {
        Operand::Set(s) => meaning_set(s),
        Operand::Int(n, _) => json!({"int": n}),
        Operand::Bool(b, _) => json!({"bool": b}),
    }
}

fn meaning_set(s: &SetExpr) -> Value {
    let terms: Vec<Value> = s
        .terms
        .iter()
        .map(|inter| {
            let joins: Vec<Value> = inter
                .joins
                .iter()
                .map(|j| {
                    let head = match &j.head {
                        JoinHead::Name(n) => json!({"name": n.value}),
                        JoinHead::Text(t, _) => json!({"text": t}),
                    };
                    let steps: Vec<Value> = j
                        .steps
                        .iter()
                        .map(|st| {
                            json!({
                                "closure": st.closure,
                                "inverse": st.inverse,
                                "name": st.name.value,
                                "not_through": st.not_through.as_ref().map(|n| n.value.as_str()),
                            })
                        })
                        .collect();
                    json!({"head": head, "steps": steps})
                })
                .collect();
            Value::Array(joins)
        })
        .collect();
    Value::Array(terms)
}

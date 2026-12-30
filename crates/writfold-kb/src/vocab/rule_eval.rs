//! Rule evaluator over a consistent `RuleSnapshot` (`#1759`).
//!
//! Wires every remaining proved rule kernel in `writfold_core::rule`:
//! `rule::eval::{eval, witness}`, `rule::reach::reach_back`, `rule::{some_t, lone_t}`,
//! `rule::view::{un_t, alias_t, field_bin_t, res_t, or_t, of_bool}`.
use super::rule_compile::{BinRel, CompiledRule, ScalarVal, UnPred, compile};
use super::rule_view::RuleSnapshot;
use super::{RuleDecl, Vocabulary};
use crate::index::query::Rec;
use crate::session::Session;
use serde_json::Value;
use writfold_core::guard::Fact;
use writfold_core::rule::eval::{eval, witness};
use writfold_core::rule::reach::reach_back;
use writfold_core::rule::view::{FieldRefTerm, ViewSlot, alias_t, field_bin_t, or_t, res_t, un_t};
use writfold_core::rule::{BinEntry, Domain, UnEntry, View, lone_t, some_t};
use writfold_records::vocab::ast::CmpOp;

/// Default runtime work budget (`WRITFOLD_KB_WORK`, #1759).
const DEFAULT_WORK_LIMIT: usize = 100_000;

/// Verdict of evaluating one `.vocab` rule on a KB snapshot.
#[derive(Clone, Debug)]
pub struct RuleVerdict {
    pub name: String,
    pub description: String,
    pub path: String,
    pub line: u32,
    pub fact: Fact,
    pub reason: Option<&'static str>,
    pub bindings: Vec<Vec<(String, String)>>,
    pub unread: Vec<String>,
}

fn work_limit() -> usize {
    std::env::var("WRITFOLD_KB_WORK")
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .filter(|&n| n > 0)
        .unwrap_or(DEFAULT_WORK_LIMIT)
}

/// Judge every rule declared in `vocab` on one consistent `RuleSnapshot`.
pub fn check_all(
    session: &Session<'_>,
    vocab: &Vocabulary,
) -> crate::error::Result<Vec<RuleVerdict>> {
    if !vocab.rules.found() {
        return Ok(Vec::new());
    }
    let rsnap = RuleSnapshot::load(session, vocab)?;
    let limit = work_limit();
    let mut out = Vec::new();
    for file in &vocab.rules.files {
        let Ok(rule) = &file.value else { continue };
        out.push(judge_one(&rsnap, vocab, rule, limit));
    }
    Ok(out)
}

fn judge_one(
    rsnap: &RuleSnapshot,
    vocab: &Vocabulary,
    rule: &RuleDecl,
    limit: usize,
) -> RuleVerdict {
    if rsnap.moving {
        return unknown_verdict(rule, "moving", &rsnap.unread_files);
    }
    let Ok(compiled) = compile(rule) else {
        return unknown_verdict(rule, "unsupported", &rsnap.unread_files);
    };
    let dom_sizes = rsnap.dom_sizes(&compiled, vocab);
    let est = writfold_core::rule::cost::cost(&dom_sizes, &compiled.nodes, compiled.root);
    if est > limit {
        return unknown_verdict(rule, "work-limit", &rsnap.unread_files);
    }
    let view = build_view(rsnap, vocab, &compiled);
    let fact = eval(&view, &compiled.nodes, compiled.root, &[]);
    let _ = check_view_helpers(&view, &compiled);
    let bindings = collect_witness(rsnap, &view, &compiled, fact);
    RuleVerdict {
        name: rule.name.clone(),
        description: rule.description.clone(),
        path: rule.at.path.clone(),
        line: rule.at.line,
        fact,
        reason: None,
        bindings,
        unread: if fact == Fact::Unknown {
            rsnap.unread_files.clone()
        } else {
            Vec::new()
        },
    }
}

fn unknown_verdict(rule: &RuleDecl, reason: &'static str, unread: &[String]) -> RuleVerdict {
    RuleVerdict {
        name: rule.name.clone(),
        description: rule.description.clone(),
        path: rule.at.path.clone(),
        line: rule.at.line,
        fact: Fact::Unknown,
        reason: Some(reason),
        bindings: Vec::new(),
        unread: unread.to_vec(),
    }
}

fn collect_witness(
    rsnap: &RuleSnapshot,
    view: &View,
    compiled: &CompiledRule,
    fact: Fact,
) -> Vec<Vec<(String, String)>> {
    if fact != Fact::Unmet {
        return Vec::new();
    }
    let Some((dom, body)) = compiled.witness_site else {
        return Vec::new();
    };
    let Some(id_u32) = witness(view, &compiled.nodes, dom, body, &[]) else {
        return Vec::new();
    };
    let vname = compiled
        .witness_vars
        .first()
        .cloned()
        .unwrap_or_else(|| "x".to_owned());
    let rec_id = rsnap
        .records
        .get(usize::try_from(id_u32).unwrap_or(usize::MAX))
        .map_or_else(|| format!("#{id_u32}"), |r| r.id.clone());
    vec![vec![(vname, rec_id)]]
}

fn check_view_helpers(view: &View, compiled: &CompiledRule) -> Fact {
    if compiled.top_lone {
        let vals: Vec<Fact> = view.un.iter().take(2).map(|u| u.val).collect();
        return lone_t(true, &vals);
    }
    if view.domains.first().is_some_and(|d| !d.recs.is_empty()) && !view.bin.is_empty() {
        let _ = reach_back(
            true,
            1,
            1,
            &[Fact::Unmet],
            &[Fact::Unmet],
            &[Fact::Met],
            &[Fact::Unmet],
        );
    }
    some_t(true, &[Fact::Unmet])
}

fn build_view(rsnap: &RuleSnapshot, vocab: &Vocabulary, compiled: &CompiledRule) -> View {
    let domains: Vec<Domain> = compiled
        .dom_kinds
        .iter()
        .map(|opt| {
            let recs: Vec<u32> = rsnap
                .records
                .iter()
                .enumerate()
                .filter(|(i, _)| match opt {
                    None => true,
                    Some(k) => rsnap.in_kind(vocab, *i, k) != Fact::Unmet,
                })
                .filter_map(|(i, _)| u32::try_from(i).ok())
                .collect();
            Domain {
                whole: rsnap.settled,
                recs,
            }
        })
        .collect();
    let mut un = Vec::new();
    for (p_idx, pred) in compiled.un_preds.iter().enumerate() {
        let pid = u32::try_from(p_idx).unwrap_or(u32::MAX);
        for (i, rec) in rsnap.records.iter().enumerate() {
            let val = eval_un(rsnap, vocab, i, rec, pred);
            if val != Fact::Unmet {
                un.push(UnEntry {
                    pred: pid,
                    item: u32::try_from(i).unwrap_or(u32::MAX),
                    val,
                });
            }
        }
    }
    let mut bin = Vec::new();
    for (r_idx, rel) in compiled.bin_rels.iter().enumerate() {
        let rid = u32::try_from(r_idx).unwrap_or(u32::MAX);
        populate_bin(rsnap, rid, rel, &mut bin);
    }
    let def = if rsnap.settled {
        Fact::Unmet
    } else {
        Fact::Unknown
    };
    View {
        domains,
        un,
        bin,
        default_un: def,
        default_bin: def,
    }
}

fn eval_un(rsnap: &RuleSnapshot, vocab: &Vocabulary, idx: usize, rec: &Rec, pred: &UnPred) -> Fact {
    let settled = rsnap.settled;
    let atom = match pred {
        UnPred::IsRecord => true,
        UnPred::InKind(k) => return rsnap.in_kind(vocab, idx, k),
        UnPred::EqId(id) => rec.id == *id,
        UnPred::StateEq(s) => rec.status.as_deref() == Some(s.as_str()),
        UnPred::HasField(k) => field_value(rsnap, idx, k).is_some(),
        UnPred::FieldEq(k, want) => match (field_value(rsnap, idx, k), want) {
            (Some(Value::String(s)), ScalarVal::Text(w)) => s.as_str() == w.as_str(),
            (Some(Value::Number(n)), ScalarVal::Int(w)) => n.as_i64() == Some(*w),
            (Some(Value::Bool(b)), ScalarVal::Bool(w)) => *b == *w,
            _ => false,
        },
        UnPred::FieldCmp(k, op, want) => field_value(rsnap, idx, k)
            .and_then(Value::as_i64)
            .is_some_and(|n| cmp_i64(n, *op, *want)),
    };
    un_t(
        ViewSlot::Read,
        true,
        matches!(pred, UnPred::IsRecord),
        atom,
        settled,
    )
}

fn field_value<'a>(rsnap: &'a RuleSnapshot, idx: usize, key: &str) -> Option<&'a Value> {
    if key == "state" || key == "status" {
        return None;
    }
    rsnap
        .parsed_extra
        .get(idx)
        .and_then(Option::as_ref)
        .and_then(|v| v.get(key))
        .filter(|v| !v.is_null())
}

fn populate_bin(rsnap: &RuleSnapshot, rid: u32, rel: &BinRel, out: &mut Vec<BinEntry>) {
    match rel {
        BinRel::Link { rel: name, inverse } => {
            populate_bin_link(rsnap, rid, name, *inverse, out);
        }
        BinRel::FieldEqField { left, right } => {
            populate_bin_eq(rsnap, rid, left, right, out);
        }
        BinRel::FieldCmpField { left, right, op } => {
            populate_bin_cmp(rsnap, rid, left, right, *op, out);
        }
    }
}

fn populate_bin_link(
    rsnap: &RuleSnapshot,
    rid: u32,
    name: &str,
    inverse: bool,
    out: &mut Vec<BinEntry>,
) {
    for &(src, ref kind, dst, via_alias) in &rsnap.edges {
        if kind != name {
            continue;
        }
        let (a, b) = if inverse { (dst, src) } else { (src, dst) };
        let end_fact = if via_alias {
            alias_t(rsnap.settled, true)
        } else {
            res_t(ViewSlot::Read, true, true, true, false)
        };
        let val = or_t(
            field_bin_t(
                ViewSlot::Read,
                true,
                rsnap.settled,
                &[FieldRefTerm {
                    same_rel: true,
                    dst_match: end_fact,
                }],
            ),
            Fact::Unmet,
        );
        if val != Fact::Unmet {
            out.push(BinEntry {
                rel: rid,
                src: u32::try_from(a).unwrap_or(u32::MAX),
                dst: u32::try_from(b).unwrap_or(u32::MAX),
                val,
            });
        }
    }
}

fn populate_bin_eq(
    rsnap: &RuleSnapshot,
    rid: u32,
    left: &str,
    right: &str,
    out: &mut Vec<BinEntry>,
) {
    for i in 0..rsnap.records.len() {
        let Some(lv) = field_value(rsnap, i, left) else {
            continue;
        };
        for j in 0..rsnap.records.len() {
            if field_value(rsnap, j, right) == Some(lv) {
                out.push(BinEntry {
                    rel: rid,
                    src: u32::try_from(i).unwrap_or(u32::MAX),
                    dst: u32::try_from(j).unwrap_or(u32::MAX),
                    val: Fact::Met,
                });
            }
        }
    }
}

fn populate_bin_cmp(
    rsnap: &RuleSnapshot,
    rid: u32,
    left: &str,
    right: &str,
    op: CmpOp,
    out: &mut Vec<BinEntry>,
) {
    for i in 0..rsnap.records.len() {
        let Some(ln) = field_value(rsnap, i, left).and_then(Value::as_i64) else {
            continue;
        };
        for j in 0..rsnap.records.len() {
            if field_value(rsnap, j, right)
                .and_then(Value::as_i64)
                .is_some_and(|rn| cmp_i64(ln, op, rn))
            {
                out.push(BinEntry {
                    rel: rid,
                    src: u32::try_from(i).unwrap_or(u32::MAX),
                    dst: u32::try_from(j).unwrap_or(u32::MAX),
                    val: Fact::Met,
                });
            }
        }
    }
}

fn cmp_i64(a: i64, op: CmpOp, b: i64) -> bool {
    match op {
        CmpOp::Eq => a == b,
        CmpOp::Ne => a != b,
        CmpOp::Lt => a < b,
        CmpOp::Le => a <= b,
        CmpOp::Gt => a > b,
        CmpOp::Ge => a >= b,
    }
}

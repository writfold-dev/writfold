//! Compiler from `.vocab` `Formula` AST to `writfold_core::rule::Node` arena,
//! planner (`rule::plan::plan`), and cost estimator (`rule::cost::cost`, #1759).
use super::RuleDecl;
use super::rule_compile_set::narrow_kind_hint;
use crate::defs::Sink;
use writfold_core::rule::Node;
use writfold_core::rule::cost::cost;
use writfold_core::rule::plan::plan;
use writfold_records::vocab::ast::*;
use writfold_sources::diag::Report;

/// Maximum plan cost allowed by `kb lint` before refusing with `policy.cost` (#1759).
pub const POLICY_COST_LIMIT: usize = 10_000_000;

/// Scalar literal for unary field comparisons.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ScalarVal {
    Text(String),
    Int(i64),
    Bool(bool),
}

/// One unary predicate slot in a compiled rule's `View`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum UnPred {
    IsRecord,
    InKind(String),
    EqId(String),
    StateEq(String),
    FieldEq(String, ScalarVal),
    FieldCmp(String, CmpOp, i64),
    HasField(String),
}

/// One binary relation slot in a compiled rule's `View`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BinRel {
    Link {
        rel: String,
        inverse: bool,
    },
    FieldEqField {
        left: String,
        right: String,
    },
    FieldCmpField {
        left: String,
        right: String,
        op: CmpOp,
    },
}

/// Compiled and planned rule ready for `rule::eval::eval` and `rule::cost::cost`.
#[derive(Clone, Debug)]
pub struct CompiledRule {
    pub name: String,
    pub description: String,
    pub nodes: Vec<Node>,
    pub root: usize,
    pub witness_site: Option<(usize, usize)>,
    pub witness_vars: Vec<String>,
    pub un_preds: Vec<UnPred>,
    pub bin_rels: Vec<BinRel>,
    pub dom_kinds: Vec<Option<String>>,
    pub top_lone: bool,
}

pub(super) struct Builder {
    pub(super) nodes: Vec<Node>,
    pub(super) un_preds: Vec<UnPred>,
    pub(super) bin_rels: Vec<BinRel>,
    pub(super) dom_kinds: Vec<Option<String>>,
    pub(super) env: Vec<String>,
}

impl Builder {
    fn new() -> Self {
        let mut b = Self {
            nodes: Vec::new(),
            un_preds: Vec::new(),
            bin_rels: Vec::new(),
            dom_kinds: vec![None],
            env: Vec::new(),
        };
        let _ = b.un_id(UnPred::IsRecord);
        b
    }

    pub(super) fn push(&mut self, node: Node) -> usize {
        let idx = self.nodes.len();
        self.nodes.push(node);
        idx
    }

    pub(super) fn un_id(&mut self, p: UnPred) -> u32 {
        if let Some(pos) = self.un_preds.iter().position(|x| x == &p) {
            return u32::try_from(pos).unwrap_or(u32::MAX);
        }
        let pos = self.un_preds.len();
        self.un_preds.push(p);
        u32::try_from(pos).unwrap_or(u32::MAX)
    }

    pub(super) fn bin_id(&mut self, r: BinRel) -> u32 {
        if let Some(pos) = self.bin_rels.iter().position(|x| x == &r) {
            return u32::try_from(pos).unwrap_or(u32::MAX);
        }
        let pos = self.bin_rels.len();
        self.bin_rels.push(r);
        u32::try_from(pos).unwrap_or(u32::MAX)
    }

    pub(super) fn dom_for_kind(&mut self, kind: Option<&str>) -> usize {
        let want = kind.map(str::to_owned);
        if let Some(pos) = self.dom_kinds.iter().position(|k| k == &want) {
            return pos;
        }
        let pos = self.dom_kinds.len();
        self.dom_kinds.push(want);
        pos
    }

    pub(super) fn lookup_var(&self, name: &str) -> Option<usize> {
        let pos = self.env.iter().rposition(|v| v == name)?;
        Some(self.env.len().saturating_sub(1).saturating_sub(pos))
    }

    pub(super) fn mk_not(&mut self, child: usize) -> usize {
        self.push(Node::Not { child })
    }

    pub(super) fn mk_and(&mut self, left: usize, right: usize) -> usize {
        self.push(Node::And { left, right })
    }

    pub(super) fn mk_or(&mut self, left: usize, right: usize) -> usize {
        let nl = self.mk_not(left);
        let nr = self.mk_not(right);
        let both = self.mk_and(nl, nr);
        self.mk_not(both)
    }

    fn mk_implies(&mut self, left: usize, right: usize) -> usize {
        let nr = self.mk_not(right);
        let both = self.mk_and(left, nr);
        self.mk_not(both)
    }

    pub(super) fn mk_is_record(&mut self, var: usize) -> usize {
        let pred = self.un_id(UnPred::IsRecord);
        self.push(Node::Un { pred, var })
    }

    fn compile_formula(&mut self, f: &Formula) -> Result<usize, String> {
        match f {
            Formula::Paren { inner, .. } => self.compile_formula(inner),
            Formula::Not { inner, .. } => {
                let c = self.compile_formula(inner)?;
                Ok(self.mk_not(c))
            }
            Formula::Bin {
                op, left, right, ..
            } => {
                let l = self.compile_formula(left)?;
                let r = self.compile_formula(right)?;
                Ok(match op {
                    BinOp::And => self.mk_and(l, r),
                    BinOp::Or => self.mk_or(l, r),
                    BinOp::Implies => self.mk_implies(l, r),
                    BinOp::Iff => {
                        let lr = self.mk_implies(l, r);
                        let rl = self.mk_implies(r, l);
                        self.mk_and(lr, rl)
                    }
                })
            }
            Formula::Quant {
                kind, vars, body, ..
            } => self.compile_quant(*kind, vars, body),
            Formula::SetTest { kind, set, .. } => self.compile_set_test(*kind, set),
            Formula::In {
                negated,
                left,
                right,
                ..
            } => self.compile_in(*negated, left, right),
            Formula::Cmp {
                op, left, right, ..
            } => self.compile_cmp(*op, left, right),
        }
    }

    fn compile_quant(
        &mut self,
        kind: QuantKind,
        vars: &[VarDecl],
        body: &Formula,
    ) -> Result<usize, String> {
        let mut flat: Vec<(String, &SetExpr, Vec<String>)> = Vec::new();
        for vd in vars {
            let mut earlier = Vec::new();
            for n in &vd.names {
                let disj_with = if vd.disj { earlier.clone() } else { Vec::new() };
                flat.push((n.value.clone(), &vd.set, disj_with));
                earlier.push(n.value.clone());
            }
        }
        match kind {
            QuantKind::Some => self.compile_exists(&flat, body, false),
            QuantKind::No => {
                let ex = self.compile_exists(&flat, body, false)?;
                Ok(self.mk_not(ex))
            }
            QuantKind::All => {
                let ex = self.compile_exists(&flat, body, true)?;
                Ok(self.mk_not(ex))
            }
            QuantKind::Lone => self.compile_lone(&flat, body),
            QuantKind::One => {
                let ex = self.compile_exists(&flat, body, false)?;
                let ln = self.compile_lone(&flat, body)?;
                Ok(self.mk_and(ex, ln))
            }
        }
    }

    fn compile_exists(
        &mut self,
        bindings: &[(String, &SetExpr, Vec<String>)],
        body: &Formula,
        negate_body: bool,
    ) -> Result<usize, String> {
        let Some(((name, set, disj_with), rest)) = bindings.split_first() else {
            let b = self.compile_formula(body)?;
            return Ok(if negate_body { self.mk_not(b) } else { b });
        };
        let dom = self.dom_for_kind(narrow_kind_hint(set));
        self.env.push(name.clone());
        let is_rec = self.mk_is_record(0);
        let mem = self.compile_var_in_set(0, set)?;
        let mut guard = self.mk_and(is_rec, mem);
        for other in disj_with {
            if let Some(other_idx) = self.lookup_var(other) {
                let same = self.push(Node::Same {
                    left: 0,
                    right: other_idx,
                });
                let diff = self.mk_not(same);
                guard = self.mk_and(guard, diff);
            }
        }
        let inner = self.compile_exists(rest, body, negate_body)?;
        self.env.pop();
        let conj = self.mk_and(guard, inner);
        Ok(self.push(Node::Some { dom, body: conj }))
    }

    fn compile_lone(
        &mut self,
        bindings: &[(String, &SetExpr, Vec<String>)],
        body: &Formula,
    ) -> Result<usize, String> {
        let Some((name, set, _)) = bindings.first() else {
            return self.compile_formula(body);
        };
        let dom = self.dom_for_kind(narrow_kind_hint(set));
        self.env.push(name.clone());
        let g1 = self.compile_guarded_body(set, body)?;
        self.env.push(name.clone());
        let g2 = self.compile_guarded_body(set, body)?;
        let same = self.push(Node::Same { left: 0, right: 1 });
        let diff = self.mk_not(same);
        let pair = self.mk_and(g2, diff);
        let inner = self.push(Node::Some { dom, body: pair });
        self.env.pop();
        let both = self.mk_and(g1, inner);
        let outer = self.push(Node::Some { dom, body: both });
        self.env.pop();
        Ok(self.mk_not(outer))
    }

    fn compile_guarded_body(&mut self, set: &SetExpr, body: &Formula) -> Result<usize, String> {
        let r = self.mk_is_record(0);
        let m = self.compile_var_in_set(0, set)?;
        let b = self.compile_formula(body)?;
        let rm = self.mk_and(r, m);
        Ok(self.mk_and(rm, b))
    }
}

/// Compile and plan a `.vocab` `RuleDecl` using proved `rule::plan::plan`.
pub fn compile(rule: &RuleDecl) -> Result<CompiledRule, String> {
    let mut b = Builder::new();
    let raw_root = b.compile_formula(&rule.formula)?;
    let (witness_site, witness_vars, top_lone) = match &rule.formula {
        Formula::Quant {
            kind: QuantKind::No | QuantKind::All,
            vars,
            ..
        } => {
            let names: Vec<String> = vars
                .iter()
                .flat_map(|vd| vd.names.iter().map(|n| n.value.clone()))
                .collect();
            let site = match b.nodes.get(raw_root).copied() {
                Some(Node::Not { child }) => match b.nodes.get(child).copied() {
                    Some(Node::Some { dom, body }) => {
                        let negated = b.mk_not(body);
                        Some((dom, negated))
                    }
                    _ => None,
                },
                _ => None,
            };
            (site, names, false)
        }
        Formula::Quant {
            kind: QuantKind::Lone | QuantKind::One,
            ..
        }
        | Formula::SetTest {
            kind: SetQuant::Lone | SetQuant::One,
            ..
        } => (None, Vec::new(), true),
        _ => (None, Vec::new(), false),
    };
    let (mut planned_nodes, planned_root) = plan(&b.nodes, raw_root);
    let witness_site = witness_site.and_then(|(dom, _)| {
        // Re-derive the witness body on `planned_nodes` so indices stay valid after planning.
        match planned_nodes.get(planned_root).copied() {
            Some(Node::Not { child }) => match planned_nodes.get(child).copied() {
                Some(Node::Some { dom: pd, body }) => {
                    let negated = planned_nodes.len();
                    planned_nodes.push(Node::Not { child: body });
                    Some((pd, negated))
                }
                _ => Some((dom, planned_root)),
            },
            _ => None,
        }
    });
    Ok(CompiledRule {
        name: rule.name.clone(),
        description: rule.description.clone(),
        nodes: planned_nodes,
        root: planned_root,
        witness_site,
        witness_vars,
        un_preds: b.un_preds,
        bin_rels: b.bin_rels,
        dom_kinds: b.dom_kinds,
        top_lone,
    })
}

/// Check the estimated plan cost of `compiled` via proved `rule::cost::cost`,
/// emitting `error[policy.cost]` when it exceeds `POLICY_COST_LIMIT`.
pub fn check_cost(
    rule: &RuleDecl,
    text: &str,
    compiled: &CompiledRule,
    dom_sizes: &[usize],
    report: &mut Report,
) -> usize {
    let est = cost(dom_sizes, &compiled.nodes, compiled.root);
    if est > POLICY_COST_LIMIT {
        let mut sink = Sink::new(&rule.at.path, text);
        sink.error(
            "policy.cost",
            Some(rule.span),
            format!(
                "rule `{}` plan cost is {est} (limit {POLICY_COST_LIMIT})",
                rule.name
            ),
        )
        .label("plan cost above limit")
        .help(
            "take the second variable from the first: all s: service, d: s.depends-on & database | ..."
                .into(),
        );
        report.extend(sink.report());
    }
    est
}

//! Set, join, and relation-step compilation helpers for `.vocab` rules (#1759).
use super::rule_compile::{BinRel, Builder, ScalarVal, UnPred};
use writfold_core::rule::Node;
use writfold_records::vocab::ast::*;

impl Builder {
    pub(super) fn compile_set_test(
        &mut self,
        kind: SetQuant,
        set: &SetExpr,
    ) -> Result<usize, String> {
        if let Some((var_idx, field)) = scalar_field_of_set(self, set) {
            let pred = self.un_id(UnPred::HasField(field));
            let has = self.push(Node::Un { pred, var: var_idx });
            return Ok(match kind {
                SetQuant::Some | SetQuant::One => has,
                SetQuant::No => self.mk_not(has),
                SetQuant::Lone => {
                    let tru = self.mk_is_record(var_idx);
                    let f = self.mk_not(tru);
                    self.mk_or(tru, f)
                }
            });
        }
        let dom = self.dom_for_kind(narrow_kind_hint(set));
        let ex = self.compile_exists_in_set(dom, set)?;
        match kind {
            SetQuant::Some => Ok(ex),
            SetQuant::No => Ok(self.mk_not(ex)),
            SetQuant::Lone | SetQuant::One => {
                let lone = self.compile_lone_in_set(dom, set)?;
                Ok(if kind == SetQuant::One {
                    self.mk_and(ex, lone)
                } else {
                    lone
                })
            }
        }
    }

    fn compile_exists_in_set(&mut self, dom: usize, set: &SetExpr) -> Result<usize, String> {
        self.env.push("__set".into());
        let r = self.mk_is_record(0);
        let m = self.compile_var_in_set(0, set)?;
        let gm = self.mk_and(r, m);
        let ex = self.push(Node::Some { dom, body: gm });
        self.env.pop();
        Ok(ex)
    }

    fn compile_lone_in_set(&mut self, dom: usize, set: &SetExpr) -> Result<usize, String> {
        self.env.push("__set1".into());
        let r1 = self.mk_is_record(0);
        let m1 = self.compile_var_in_set(0, set)?;
        let gm1 = self.mk_and(r1, m1);
        self.env.push("__set2".into());
        let r2 = self.mk_is_record(0);
        let m2 = self.compile_var_in_set(0, set)?;
        let gm2 = self.mk_and(r2, m2);
        let same = self.push(Node::Same { left: 0, right: 1 });
        let diff = self.mk_not(same);
        let p = self.mk_and(gm2, diff);
        let in2 = self.push(Node::Some { dom, body: p });
        self.env.pop();
        let both = self.mk_and(gm1, in2);
        let two = self.push(Node::Some { dom, body: both });
        self.env.pop();
        Ok(self.mk_not(two))
    }

    pub(super) fn compile_in(
        &mut self,
        negated: bool,
        left: &Operand,
        right: &SetExpr,
    ) -> Result<usize, String> {
        let Operand::Set(ls) = left else {
            return Err("left side of `in` must be a record or variable".into());
        };
        let Some(var_idx) = bare_var_of_set(self, ls) else {
            return Err("left side of `in` must name a bound variable".into());
        };
        let mem = self.compile_var_in_set(var_idx, right)?;
        Ok(if negated { self.mk_not(mem) } else { mem })
    }

    pub(super) fn compile_cmp(
        &mut self,
        op: CmpOp,
        left: &Operand,
        right: &Operand,
    ) -> Result<usize, String> {
        if let (Operand::Set(ls), Operand::Set(rs)) = (left, right)
            && let (Some(lv), Some(rv)) = (bare_var_of_set(self, ls), bare_var_of_set(self, rs))
        {
            let same = self.push(Node::Same {
                left: lv,
                right: rv,
            });
            return Ok(if op == CmpOp::Ne {
                self.mk_not(same)
            } else {
                same
            });
        }
        if let Some(node) = self.try_field_vs_lit(op, left, right) {
            return Ok(node);
        }
        if let Some(node) = self.try_field_vs_lit(flip_cmp(op), right, left) {
            return Ok(node);
        }
        if let (Operand::Set(ls), Operand::Set(rs)) = (left, right)
            && let (Some((lv, lf)), Some((rv, rf))) =
                (scalar_field_of_set(self, ls), scalar_field_of_set(self, rs))
        {
            let rel = match op {
                CmpOp::Eq | CmpOp::Ne => self.bin_id(BinRel::FieldEqField {
                    left: lf,
                    right: rf,
                }),
                _ => self.bin_id(BinRel::FieldCmpField {
                    left: lf,
                    right: rf,
                    op,
                }),
            };
            let cmp = self.push(Node::Bin {
                rel,
                left: lv,
                right: rv,
            });
            return Ok(if op == CmpOp::Ne {
                self.mk_not(cmp)
            } else {
                cmp
            });
        }
        Err("unsupported comparison operand shape".into())
    }

    fn try_field_vs_lit(&mut self, op: CmpOp, left: &Operand, right: &Operand) -> Option<usize> {
        let Operand::Set(ls) = left else { return None };
        let (var_idx, field) = scalar_field_of_set(self, ls)?;
        let lit = operand_scalar(right)?;
        let pred = match (op, field.as_str(), lit) {
            (CmpOp::Eq | CmpOp::Ne, "state", ScalarVal::Text(s)) => self.un_id(UnPred::StateEq(s)),
            (CmpOp::Eq | CmpOp::Ne, _, val) => self.un_id(UnPred::FieldEq(field, val)),
            (_, _, ScalarVal::Int(n)) => self.un_id(UnPred::FieldCmp(field, op, n)),
            _ => return None,
        };
        let atom = self.push(Node::Un { pred, var: var_idx });
        Some(if op == CmpOp::Ne {
            self.mk_not(atom)
        } else {
            atom
        })
    }

    /// Encode `target_var ∈ set` in `self.nodes`.
    pub(super) fn compile_var_in_set(
        &mut self,
        target_var: usize,
        set: &SetExpr,
    ) -> Result<usize, String> {
        let mut acc: Option<usize> = None;
        for inter in &set.terms {
            let term = self.compile_var_in_inter(target_var, inter)?;
            acc = Some(match acc {
                None => term,
                Some(prev) => self.mk_or(prev, term),
            });
        }
        acc.ok_or_else(|| "empty set".into())
    }

    fn compile_var_in_inter(
        &mut self,
        target_var: usize,
        inter: &InterExpr,
    ) -> Result<usize, String> {
        let mut acc: Option<usize> = None;
        for join in &inter.joins {
            let part = self.compile_var_in_join(target_var, join)?;
            acc = Some(match acc {
                None => part,
                Some(prev) => self.mk_and(prev, part),
            });
        }
        acc.ok_or_else(|| "empty intersection".into())
    }

    fn compile_var_in_join(&mut self, target_var: usize, join: &JoinExpr) -> Result<usize, String> {
        if join.steps.is_empty() {
            return Ok(self.compile_join_head(target_var, &join.head));
        }
        let head_var = match &join.head {
            JoinHead::Name(n) => self.lookup_var(&n.value),
            JoinHead::Text(_, _) => None,
        };
        if let Some(src_var) = head_var {
            return self.compile_steps_from_var(src_var, target_var, &join.steps);
        }
        let dom = match &join.head {
            JoinHead::Name(n) => self.dom_for_kind(Some(&n.value)),
            JoinHead::Text(_, _) => 0,
        };
        self.env.push("__head".into());
        let shifted_target = target_var.saturating_add(1);
        let head_guard = self.compile_join_head(0, &join.head);
        let rest = self.compile_steps_from_var(0, shifted_target, &join.steps)?;
        let is_rec = self.mk_is_record(0);
        let hg = self.mk_and(is_rec, head_guard);
        let both = self.mk_and(hg, rest);
        self.env.pop();
        Ok(self.push(Node::Some { dom, body: both }))
    }

    fn compile_join_head(&mut self, target_var: usize, head: &JoinHead) -> usize {
        match head {
            JoinHead::Text(id, _) => {
                let pred = self.un_id(UnPred::EqId(id.clone()));
                self.push(Node::Un {
                    pred,
                    var: target_var,
                })
            }
            JoinHead::Name(n) => {
                if let Some(var_idx) = self.lookup_var(&n.value) {
                    self.push(Node::Same {
                        left: target_var,
                        right: var_idx,
                    })
                } else {
                    let pred = self.un_id(UnPred::InKind(n.value.clone()));
                    self.push(Node::Un {
                        pred,
                        var: target_var,
                    })
                }
            }
        }
    }

    fn compile_steps_from_var(
        &mut self,
        src_var: usize,
        dst_var: usize,
        steps: &[Step],
    ) -> Result<usize, String> {
        let Some((step, rest)) = steps.split_first() else {
            return Ok(self.push(Node::Same {
                left: src_var,
                right: dst_var,
            }));
        };
        if rest.is_empty() {
            return Ok(self.compile_one_step(src_var, dst_var, step));
        }
        self.env.push("__mid".into());
        let is_rec = self.mk_is_record(0);
        let first = self.compile_one_step(src_var.saturating_add(1), 0, step);
        let tail = self.compile_steps_from_var(0, dst_var.saturating_add(1), rest)?;
        let fg = self.mk_and(is_rec, first);
        let both = self.mk_and(fg, tail);
        self.env.pop();
        Ok(self.push(Node::Some { dom: 0, body: both }))
    }

    fn compile_one_step(&mut self, src_var: usize, dst_var: usize, step: &Step) -> usize {
        let rel = self.bin_id(BinRel::Link {
            rel: step.name.value.clone(),
            inverse: step.inverse,
        });
        if !step.closure {
            return self.push(Node::Bin {
                rel,
                left: src_var,
                right: dst_var,
            });
        }
        let edge = self.push(Node::Bin {
            rel,
            left: 1,
            right: 0,
        });
        let body = if let Some(guard_kind) = &step.not_through {
            let g_pred = self.un_id(UnPred::InKind(guard_kind.value.clone()));
            let u_in_g = self.push(Node::Un {
                pred: g_pred,
                var: 1,
            });
            let not_g = self.mk_not(u_in_g);
            let u_is_src = self.push(Node::Same {
                left: 1,
                right: src_var.saturating_add(2),
            });
            let allowed_u = self.mk_or(u_is_src, not_g);
            self.mk_and(edge, allowed_u)
        } else {
            edge
        };
        self.push(Node::Reach {
            dom: 0,
            body,
            src: src_var,
            dst: dst_var,
        })
    }
}

pub(super) fn narrow_kind_hint(set: &SetExpr) -> Option<&str> {
    if set.terms.len() != 1 {
        return None;
    }
    let inter = set.terms.first()?;
    for j in &inter.joins {
        if j.steps.is_empty()
            && let JoinHead::Name(n) = &j.head
        {
            return Some(n.value.as_str());
        }
    }
    None
}

pub(super) fn bare_var_of_set(b: &Builder, set: &SetExpr) -> Option<usize> {
    if set.terms.len() != 1 {
        return None;
    }
    let inter = set.terms.first()?;
    if inter.joins.len() != 1 {
        return None;
    }
    let j = inter.joins.first()?;
    if !j.steps.is_empty() {
        return None;
    }
    let JoinHead::Name(n) = &j.head else {
        return None;
    };
    b.lookup_var(&n.value)
}

pub(super) fn scalar_field_of_set(b: &Builder, set: &SetExpr) -> Option<(usize, String)> {
    if set.terms.len() != 1 {
        return None;
    }
    let inter = set.terms.first()?;
    if inter.joins.len() != 1 {
        return None;
    }
    let j = inter.joins.first()?;
    if j.steps.len() != 1 {
        return None;
    }
    let step = j.steps.first()?;
    if step.closure || step.inverse {
        return None;
    }
    let JoinHead::Name(n) = &j.head else {
        return None;
    };
    let var_idx = b.lookup_var(&n.value)?;
    Some((var_idx, step.name.value.clone()))
}

pub(super) fn operand_scalar(op: &Operand) -> Option<ScalarVal> {
    match op {
        Operand::Int(n, _) => Some(ScalarVal::Int(*n)),
        Operand::Bool(b, _) => Some(ScalarVal::Bool(*b)),
        Operand::Set(s) => {
            if s.terms.len() == 1
                && let Some(inter) = s.terms.first()
                && inter.joins.len() == 1
                && let Some(j) = inter.joins.first()
                && j.steps.is_empty()
                && let JoinHead::Text(t, _) = &j.head
            {
                Some(ScalarVal::Text(t.clone()))
            } else {
                None
            }
        }
    }
}

pub(super) fn flip_cmp(op: CmpOp) -> CmpOp {
    match op {
        CmpOp::Eq => CmpOp::Eq,
        CmpOp::Ne => CmpOp::Ne,
        CmpOp::Lt => CmpOp::Gt,
        CmpOp::Le => CmpOp::Ge,
        CmpOp::Gt => CmpOp::Lt,
        CmpOp::Ge => CmpOp::Le,
    }
}

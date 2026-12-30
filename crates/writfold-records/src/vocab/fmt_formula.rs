//! Formula formatting for canonical `.vocab` rendering (#1815).
use super::ast::*;
use super::fmt::fmt_names;
use super::words::{format_name, format_text};

/// Format a formula with minimal parentheses (precedence: 0=or, 1=iff, 2=implies, 3=and, 4=neg).
pub fn fmt_formula(f: &Formula, parent_prec: u8, need_closed: bool) -> String {
    match f {
        Formula::Paren { inner, .. } => fmt_formula(inner, parent_prec, need_closed),
        Formula::Bin {
            op, left, right, ..
        } => {
            let (prec, word, l_prec, r_prec) = match op {
                BinOp::Or => (0, "or", 0, 1),
                BinOp::Iff => (1, "iff", 1, 2),
                BinOp::Implies => (2, "implies", 3, 2),
                BinOp::And => (3, "and", 3, 4),
            };
            let lhs = fmt_formula(left, l_prec, true);
            let rhs = fmt_formula(right, r_prec, need_closed);
            let expr = format!("{lhs} {word} {rhs}");
            if prec < parent_prec {
                format!("({expr})")
            } else {
                expr
            }
        }
        Formula::Not { inner, .. } => format!("not {}", fmt_formula(inner, 4, need_closed)),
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
            let vs: Vec<String> = vars
                .iter()
                .map(|v| {
                    let d = if v.disj { "disj " } else { "" };
                    format!("{d}{}: {}", fmt_names(&v.names, ", "), fmt_set(&v.set))
                })
                .collect();
            let expr = format!("{kw} {} | {}", vs.join(", "), fmt_formula(body, 0, false));
            if need_closed {
                format!("({expr})")
            } else {
                expr
            }
        }
        Formula::SetTest { kind, set, .. } => {
            let kw = match kind {
                SetQuant::Some => "some",
                SetQuant::No => "no",
                SetQuant::Lone => "lone",
                SetQuant::One => "one",
            };
            format!("{kw} {}", fmt_set(set))
        }
        Formula::In {
            negated,
            left,
            right,
            ..
        } => {
            let kw = if *negated { "not in" } else { "in" };
            format!("{} {kw} {}", fmt_operand(left), fmt_set(right))
        }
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
            format!("{} {sym} {}", fmt_operand(left), fmt_operand(right))
        }
    }
}

fn fmt_operand(op: &Operand) -> String {
    match op {
        Operand::Set(s) => fmt_set(s),
        Operand::Int(n, _) => n.to_string(),
        Operand::Bool(b, _) => if *b { "true" } else { "false" }.to_owned(),
    }
}

fn fmt_set(s: &SetExpr) -> String {
    s.terms
        .iter()
        .map(|inter| {
            inter
                .joins
                .iter()
                .map(fmt_join)
                .collect::<Vec<_>>()
                .join(" & ")
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

fn fmt_join(j: &JoinExpr) -> String {
    let mut out = match &j.head {
        JoinHead::Name(n) => format_name(&n.value),
        JoinHead::Text(t, _) => format_text(t),
    };
    for st in &j.steps {
        out.push('.');
        if st.closure {
            out.push('^');
        }
        if st.inverse {
            out.push('~');
        }
        out.push_str(&format_name(&st.name.value));
        if let Some(nt) = &st.not_through {
            out.push_str(" not through ");
            out.push_str(&format_name(&nt.value));
        }
    }
    out
}

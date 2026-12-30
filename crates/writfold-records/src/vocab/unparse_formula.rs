//! Formula token unparser for `.vocab` verification (`unparse`, step 5 of `#1815`).
use super::ast::*;
use super::unparse::{push_names, push_word};

pub(super) fn unparse_formula(f: &Formula, out: &mut Vec<TokVal>) {
    match f {
        Formula::Bin {
            spelling,
            left,
            right,
            ..
        } => {
            unparse_formula(left, out);
            if matches!(*spelling, "or" | "iff" | "implies" | "and") {
                push_word(out, spelling);
            } else {
                out.push(TokVal::Sym(spelling));
            }
            unparse_formula(right, out);
        }
        Formula::Not {
            spelling, inner, ..
        } => {
            if *spelling == "not" {
                push_word(out, "not");
            } else {
                out.push(TokVal::Sym(spelling));
            }
            unparse_formula(inner, out);
        }
        Formula::Quant {
            kind, vars, body, ..
        } => unparse_quant(*kind, vars, body, out),
        Formula::Paren { inner, .. } => {
            out.push(TokVal::Sym("("));
            unparse_formula(inner, out);
            out.push(TokVal::Sym(")"));
        }
        Formula::SetTest { kind, set, .. } => {
            let kw = match kind {
                SetQuant::Some => "some",
                SetQuant::No => "no",
                SetQuant::Lone => "lone",
                SetQuant::One => "one",
            };
            push_word(out, kw);
            unparse_set(set, out);
        }
        Formula::In {
            negated,
            neg_spelling,
            left,
            right,
            ..
        } => unparse_in(*negated, neg_spelling, left, right, out),
        Formula::Cmp {
            spelling,
            left,
            right,
            ..
        } => {
            unparse_operand(left, out);
            out.push(TokVal::Sym(spelling));
            unparse_operand(right, out);
        }
    }
}

fn unparse_quant(kind: QuantKind, vars: &[VarDecl], body: &Formula, out: &mut Vec<TokVal>) {
    let kw = match kind {
        QuantKind::All => "all",
        QuantKind::Some => "some",
        QuantKind::No => "no",
        QuantKind::Lone => "lone",
        QuantKind::One => "one",
    };
    push_word(out, kw);
    for (i, v) in vars.iter().enumerate() {
        if i > 0 {
            out.push(TokVal::Sym(","));
        }
        if v.disj {
            push_word(out, "disj");
        }
        push_names(out, &v.names, ",");
        out.push(TokVal::Sym(":"));
        unparse_set(&v.set, out);
    }
    out.push(TokVal::Sym("|"));
    unparse_formula(body, out);
}

fn unparse_in(
    negated: bool,
    neg_spelling: &'static str,
    left: &Operand,
    right: &SetExpr,
    out: &mut Vec<TokVal>,
) {
    unparse_operand(left, out);
    if negated {
        match neg_spelling {
            "!in" => out.push(TokVal::Sym("!in")),
            "!" => {
                out.push(TokVal::Sym("!"));
                push_word(out, "in");
            }
            _ => {
                push_word(out, "not");
                push_word(out, "in");
            }
        }
    } else {
        push_word(out, "in");
    }
    unparse_set(right, out);
}

fn unparse_operand(op: &Operand, out: &mut Vec<TokVal>) {
    match op {
        Operand::Set(s) => unparse_set(s, out),
        Operand::Int(n, _) => out.push(TokVal::Int(*n)),
        Operand::Bool(b, _) => push_word(out, if *b { "true" } else { "false" }),
    }
}

fn unparse_set(s: &SetExpr, out: &mut Vec<TokVal>) {
    for (i, inter) in s.terms.iter().enumerate() {
        if i > 0 {
            out.push(TokVal::Sym("+"));
        }
        unparse_inter(inter, out);
    }
}

fn unparse_inter(inter: &InterExpr, out: &mut Vec<TokVal>) {
    for (j, join) in inter.joins.iter().enumerate() {
        if j > 0 {
            out.push(TokVal::Sym("&"));
        }
        unparse_join(join, out);
    }
}

fn unparse_join(join: &JoinExpr, out: &mut Vec<TokVal>) {
    match &join.head {
        JoinHead::Name(n) => out.push(n.tok_val()),
        JoinHead::Text(t, _) => out.push(TokVal::Text(t.clone())),
    }
    for step in &join.steps {
        unparse_step(step, out);
    }
}

fn unparse_step(step: &Step, out: &mut Vec<TokVal>) {
    out.push(TokVal::Sym("."));
    if step.closure {
        out.push(TokVal::Sym("^"));
    }
    if step.inverse {
        out.push(TokVal::Sym("~"));
    }
    out.push(step.name.tok_val());
    if let Some(nt) = &step.not_through {
        push_word(out, "not");
        push_word(out, "through");
        out.push(nt.tok_val());
    }
}

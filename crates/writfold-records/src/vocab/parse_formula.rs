//! Recursive-descent parser for Alloy-style rule formulas (#1815).
use super::ast::*;
use super::parse::Parser;
use writfold_core::diag::Span;

pub(crate) fn parse_formula(p: &mut Parser<'_>) -> Result<Formula, Diag> {
    let mut left = parse_iff(p)?;
    while let Some(spelling) = eat_or(p) {
        let right = parse_iff(p)?;
        let span = span_join(formula_span(&left).start, formula_span(&right).end);
        left = Formula::Bin {
            op: BinOp::Or,
            spelling,
            left: Box::new(left),
            right: Box::new(right),
            span,
        };
    }
    Ok(left)
}

fn parse_iff(p: &mut Parser<'_>) -> Result<Formula, Diag> {
    let mut left = parse_imp(p)?;
    while let Some(spelling) = eat_iff(p) {
        let right = parse_imp(p)?;
        let span = span_join(formula_span(&left).start, formula_span(&right).end);
        left = Formula::Bin {
            op: BinOp::Iff,
            spelling,
            left: Box::new(left),
            right: Box::new(right),
            span,
        };
    }
    Ok(left)
}

fn parse_imp(p: &mut Parser<'_>) -> Result<Formula, Diag> {
    let left = parse_and(p)?;
    if let Some(spelling) = eat_imp(p) {
        let right = parse_imp(p)?;
        let span = span_join(formula_span(&left).start, formula_span(&right).end);
        return Ok(Formula::Bin {
            op: BinOp::Implies,
            spelling,
            left: Box::new(left),
            right: Box::new(right),
            span,
        });
    }
    Ok(left)
}

fn parse_and(p: &mut Parser<'_>) -> Result<Formula, Diag> {
    let mut left = parse_neg(p)?;
    while let Some(spelling) = eat_and(p) {
        let right = parse_neg(p)?;
        let span = span_join(formula_span(&left).start, formula_span(&right).end);
        left = Formula::Bin {
            op: BinOp::And,
            spelling,
            left: Box::new(left),
            right: Box::new(right),
            span,
        };
    }
    Ok(left)
}

fn parse_neg(p: &mut Parser<'_>) -> Result<Formula, Diag> {
    let start = p.cur_span().start;
    if p.eat_word("not").is_some() {
        let inner = parse_neg(p)?;
        let span = span_join(start, formula_span(&inner).end);
        return Ok(Formula::Not {
            spelling: "not",
            inner: Box::new(inner),
            span,
        });
    }
    if p.eat_sym("!").is_some() {
        let inner = parse_neg(p)?;
        let span = span_join(start, formula_span(&inner).end);
        return Ok(Formula::Not {
            spelling: "!",
            inner: Box::new(inner),
            span,
        });
    }
    if is_quant_start(p) {
        return parse_quant(p);
    }
    parse_atom(p)
}

fn is_quant_start(p: &Parser<'_>) -> bool {
    if p.is_word(0, "all") {
        return true;
    }
    if !(p.is_word(0, "some") || p.is_word(0, "no") || p.is_word(0, "lone") || p.is_word(0, "one"))
    {
        return false;
    }
    if p.is_word(1, "disj") {
        return true;
    }
    // `some x: S | F` or `some x, y: S | F` or missing set `some x | F` -> quantifier.
    matches!(
        p.peek(1),
        Some(Token {
            val: TokVal::Word(_) | TokVal::Backtick(_),
            ..
        })
    ) && (p.is_sym(2, ":") || p.is_sym(2, ",") || p.is_sym(2, "|"))
}

fn parse_quant(p: &mut Parser<'_>) -> Result<Formula, Diag> {
    let start = p.cur_span().start;
    let kind = if p.eat_word("all").is_some() {
        QuantKind::All
    } else if p.eat_word("some").is_some() {
        QuantKind::Some
    } else if p.eat_word("no").is_some() {
        QuantKind::No
    } else if p.eat_word("lone").is_some() {
        QuantKind::Lone
    } else {
        p.expect_word("one")?;
        QuantKind::One
    };
    let mut vars = vec![parse_var_decl(p)?];
    while p.eat_sym(",").is_some() {
        vars.push(parse_var_decl(p)?);
    }
    p.expect_sym("|")?;
    let body = parse_formula(p)?;
    let span = span_join(start, formula_span(&body).end);
    Ok(Formula::Quant {
        kind,
        vars,
        body: Box::new(body),
        span,
    })
}

fn parse_var_decl(p: &mut Parser<'_>) -> Result<VarDecl, Diag> {
    let start = p.cur_span().start;
    let disj = p.eat_word("disj").is_some();
    let mut names = vec![p.expect_name("a variable name")?];
    while p.eat_sym(",").is_some() {
        names.push(p.expect_name("a variable name")?);
    }
    if p.eat_sym(":").is_none() {
        let first = names.first().map_or("s", |n| n.value.as_str());
        return Err(Diag::new(
            "rule.no-set",
            p.cur_span(),
            format!("the quantifier does not say what `{first}` ranges over"),
            "missing `: <set>`",
        )
        .with_help(format!("all {first}: service | {first}.env = \"prod\"")));
    }
    let set = parse_set(p)?;
    let end = set.span.end;
    Ok(VarDecl {
        disj,
        names,
        set,
        span: span_join(start, end),
    })
}

fn parse_atom(p: &mut Parser<'_>) -> Result<Formula, Diag> {
    let start = p.cur_span().start;
    if p.eat_sym("(").is_some() {
        let inner = parse_formula(p)?;
        let end = p.expect_sym(")")?.end;
        return Ok(Formula::Paren {
            inner: Box::new(inner),
            span: span_join(start, end),
        });
    }
    if let Some(kind) = eat_set_quant(p) {
        let set = parse_set(p)?;
        let end = set.span.end;
        return Ok(Formula::SetTest {
            kind,
            set,
            span: span_join(start, end),
        });
    }
    let left = parse_operand(p)?;
    if p.eat_word("in").is_some() {
        let right = parse_set(p)?;
        let span = span_join(start, right.span.end);
        return Ok(Formula::In {
            negated: false,
            neg_spelling: "",
            left,
            right,
            span,
        });
    }
    if p.is_word(0, "not") && p.is_word(1, "in") {
        p.expect_word("not")?;
        p.expect_word("in")?;
        let right = parse_set(p)?;
        let span = span_join(start, right.span.end);
        return Ok(Formula::In {
            negated: true,
            neg_spelling: "not",
            left,
            right,
            span,
        });
    }
    if p.eat_sym("!in").is_some() {
        let right = parse_set(p)?;
        let span = span_join(start, right.span.end);
        return Ok(Formula::In {
            negated: true,
            neg_spelling: "!in",
            left,
            right,
            span,
        });
    }
    if p.is_sym(0, "!") && p.is_word(1, "in") {
        p.expect_sym("!")?;
        p.expect_word("in")?;
        let right = parse_set(p)?;
        let span = span_join(start, right.span.end);
        return Ok(Formula::In {
            negated: true,
            neg_spelling: "!",
            left,
            right,
            span,
        });
    }
    let Some((op, spelling)) = eat_cmp(p) else {
        return Err(Diag::new(
            "syntax.expected",
            p.cur_span(),
            "expected `in`, `not in`, or a comparison (`=`, `!=`, `<`, `<=`, `>`, `>=`)",
            "expected operator",
        ));
    };
    let right = parse_operand(p)?;
    let span = span_join(start, operand_span(&right).end);
    Ok(Formula::Cmp {
        op,
        spelling,
        left,
        right,
        span,
    })
}

fn parse_operand(p: &mut Parser<'_>) -> Result<Operand, Diag> {
    if let Some((n, span)) = p.eat_int() {
        return Ok(Operand::Int(n, span));
    }
    if let Some(span) = p.eat_word("true") {
        return Ok(Operand::Bool(true, span));
    }
    if let Some(span) = p.eat_word("false") {
        return Ok(Operand::Bool(false, span));
    }
    Ok(Operand::Set(parse_set(p)?))
}

fn parse_set(p: &mut Parser<'_>) -> Result<SetExpr, Diag> {
    let first = parse_inter(p)?;
    let start = first.span.start;
    let mut end = first.span.end;
    let mut terms = vec![first];
    while p.eat_sym("+").is_some() {
        let next = parse_inter(p)?;
        end = next.span.end;
        terms.push(next);
    }
    Ok(SetExpr {
        terms,
        span: span_join(start, end),
    })
}

fn parse_inter(p: &mut Parser<'_>) -> Result<InterExpr, Diag> {
    let first = parse_join(p)?;
    let start = first.span.start;
    let mut end = first.span.end;
    let mut joins = vec![first];
    while p.eat_sym("&").is_some() {
        let next = parse_join(p)?;
        end = next.span.end;
        joins.push(next);
    }
    Ok(InterExpr {
        joins,
        span: span_join(start, end),
    })
}

fn parse_join(p: &mut Parser<'_>) -> Result<JoinExpr, Diag> {
    let (head, start, mut end) = if let Some((text, span)) = p.eat_text() {
        (JoinHead::Text(text, span), span.start, span.end)
    } else {
        let name = p.expect_name("a variable, kind, or quoted value")?;
        let s = name.span;
        (JoinHead::Name(name), s.start, s.end)
    };
    let mut steps = Vec::new();
    while p.eat_sym(".").is_some() {
        let step = parse_step(p)?;
        end = step.span.end;
        steps.push(step);
    }
    Ok(JoinExpr {
        head,
        steps,
        span: span_join(start, end),
    })
}

fn parse_step(p: &mut Parser<'_>) -> Result<Step, Diag> {
    let start = p.cur_span().start;
    let closure = p.eat_sym("^").is_some();
    let inverse = p.eat_sym("~").is_some();
    let name = p.expect_name("a relation or field name")?;
    let mut end = name.span.end;
    let not_through = if p.is_word(0, "not") && p.is_word(1, "through") {
        if !closure {
            return Err(Diag::new(
                "syntax.expected",
                p.cur_span(),
                "`not through` requires a closure (`^`)",
                "missing `^`",
            )
            .with_help("write `s.^depends-on not through gateway`"));
        }
        p.expect_word("not")?;
        p.expect_word("through")?;
        let guard = p.expect_name("a kind name")?;
        end = guard.span.end;
        Some(guard)
    } else {
        None
    };
    Ok(Step {
        closure,
        inverse,
        name,
        not_through,
        span: span_join(start, end),
    })
}

fn eat_or(p: &mut Parser<'_>) -> Option<&'static str> {
    if p.eat_word("or").is_some() {
        Some("or")
    } else if p.eat_sym("||").is_some() {
        Some("||")
    } else {
        None
    }
}

fn eat_iff(p: &mut Parser<'_>) -> Option<&'static str> {
    if p.eat_word("iff").is_some() {
        Some("iff")
    } else if p.eat_sym("<=>").is_some() {
        Some("<=>")
    } else {
        None
    }
}

fn eat_imp(p: &mut Parser<'_>) -> Option<&'static str> {
    if p.eat_word("implies").is_some() {
        Some("implies")
    } else if p.eat_sym("=>").is_some() {
        Some("=>")
    } else {
        None
    }
}

fn eat_and(p: &mut Parser<'_>) -> Option<&'static str> {
    if p.eat_word("and").is_some() {
        Some("and")
    } else if p.eat_sym("&&").is_some() {
        Some("&&")
    } else {
        None
    }
}

fn eat_set_quant(p: &mut Parser<'_>) -> Option<SetQuant> {
    if p.eat_word("some").is_some() {
        Some(SetQuant::Some)
    } else if p.eat_word("no").is_some() {
        Some(SetQuant::No)
    } else if p.eat_word("lone").is_some() {
        Some(SetQuant::Lone)
    } else if p.eat_word("one").is_some() {
        Some(SetQuant::One)
    } else {
        None
    }
}

fn eat_cmp(p: &mut Parser<'_>) -> Option<(CmpOp, &'static str)> {
    const TABLE: [(&str, CmpOp); 7] = [
        ("=", CmpOp::Eq),
        ("!=", CmpOp::Ne),
        ("<=", CmpOp::Le),
        ("=<", CmpOp::Le),
        ("<", CmpOp::Lt),
        (">=", CmpOp::Ge),
        (">", CmpOp::Gt),
    ];
    for (sym, op) in TABLE {
        if p.eat_sym(sym).is_some() {
            return Some((op, sym));
        }
    }
    None
}

pub(crate) fn formula_span(f: &Formula) -> Span {
    match f {
        Formula::Bin { span, .. }
        | Formula::Not { span, .. }
        | Formula::Quant { span, .. }
        | Formula::Paren { span, .. }
        | Formula::SetTest { span, .. }
        | Formula::In { span, .. }
        | Formula::Cmp { span, .. } => *span,
    }
}

fn operand_span(op: &Operand) -> Span {
    match op {
        Operand::Set(s) => s.span,
        Operand::Int(_, s) | Operand::Bool(_, s) => *s,
    }
}

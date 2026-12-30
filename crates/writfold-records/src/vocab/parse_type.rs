//! Field type expression parser for `.vocab` declarations (#1815).
use super::ast::*;
use super::parse::Parser;
use writfold_sources::diag::Span;

pub(super) fn parse_type(p: &mut Parser<'_>) -> Result<TypeExpr, Diag> {
    if p.is_word(0, "list") && p.is_word(1, "of") {
        let start = p.expect_word("list")?.start;
        p.expect_word("of")?;
        let elem = if p.eat_sym("(").is_some() {
            let mut alts = vec![parse_alt(p)?];
            while p.eat_sym("|").is_some() {
                alts.push(parse_alt(p)?);
            }
            p.expect_sym(")")?;
            ListElem::Group(alts)
        } else {
            ListElem::Single(parse_alt(p)?)
        };
        let mut nullable = false;
        if p.eat_sym("|").is_some() {
            if p.eat_word("null").is_some() {
                nullable = true;
            } else {
                return Err(Diag::new(
                    "syntax.expected",
                    p.cur_span(),
                    "`list of` binds one alternative; group element alternatives in brackets",
                    "expected `null` or brackets",
                )
                .with_help("write `list of (a | b)` for element alternatives, or `list of a | null` for a nullable list"));
            }
        }
        let end = p.cur_span().start;
        return Ok(TypeExpr::List {
            elem,
            nullable,
            span: span_join(start, end),
        });
    }
    let mut alts = vec![parse_alt(p)?];
    while p.eat_sym("|").is_some() {
        alts.push(parse_alt(p)?);
    }
    Ok(TypeExpr::Alts(alts))
}

fn parse_alt(p: &mut Parser<'_>) -> Result<Alt, Diag> {
    if let Some((text, span)) = p.eat_text() {
        return Ok(Alt::TextLit(text, span));
    }
    if let Some((n, span)) = p.eat_int() {
        return Ok(Alt::IntLit(n, span));
    }
    if let Some(span) = p.eat_word("text") {
        let format = if p.eat_sym("(").is_some() {
            let fmt = p.expect_name("a format name")?;
            p.expect_sym(")")?;
            Some(fmt)
        } else {
            None
        };
        return Ok(Alt::Text { format, span });
    }
    if let Some(span) = p.eat_word("int") {
        return parse_int_alt(p, span);
    }
    if let Some(span) = p.eat_word("bool") {
        return Ok(Alt::Bool(span));
    }
    if let Some(span) = p.eat_word("null") {
        return Ok(Alt::Null(span));
    }
    if let Some(span) = p.eat_word("any") {
        return Ok(Alt::Any(span));
    }
    if let Some(span) = p.eat_word("ref") {
        return Ok(Alt::Ref(span));
    }
    if p.is_word(0, "lone") || p.is_word(0, "one") || p.is_word(0, "some") {
        let w = match p.peek(0) {
            Some(Token {
                val: TokVal::Word(s),
                ..
            }) => s.as_str(),
            _ => "lone",
        };
        return Err(Diag::new(
            "field.count",
            p.cur_span(),
            format!("`{w}` counts in a rule; an optional field has a `?`"),
            "invalid field type",
        )
        .with_help("criticality?: \"low\" | \"medium\" | \"high\""));
    }
    Ok(Alt::Kind(p.expect_name("a field type")?))
}

fn parse_int_alt(p: &mut Parser<'_>, span: Span) -> Result<Alt, Diag> {
    if p.eat_sym("..").is_some() {
        let Some((hi, end)) = p.eat_int() else {
            return Err(Diag::new(
                "syntax.expected",
                p.cur_span(),
                "expected an integer upper bound after `..`",
                "expected integer",
            ));
        };
        return Ok(Alt::Int {
            min: None,
            max: Some(hi),
            has_dots: true,
            span: span_join(span.start, end.end),
        });
    }
    if let Some((lo, lo_span)) = p.eat_int() {
        p.expect_sym("..")?;
        let max = p.eat_int();
        let end = max.map_or(lo_span.end, |(_, s)| s.end);
        return Ok(Alt::Int {
            min: Some(lo),
            max: max.map(|(n, _)| n),
            has_dots: true,
            span: span_join(span.start, end),
        });
    }
    Ok(Alt::Int {
        min: None,
        max: None,
        has_dots: false,
        span,
    })
}

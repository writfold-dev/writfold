//! Parsers for `relation`, `lifecycle`, and `rule` declarations (#1815).
use super::ast::*;
use super::parse::Parser;
use super::parse_formula::parse_formula;

pub(crate) fn parse_relation(p: &mut Parser<'_>) -> Result<RelationDecl, Diag> {
    let start = p.expect_word("relation")?.start;
    let name = p.expect_name("a relation name")?;
    p.expect_sym(":")?;
    let mut pairs = vec![parse_pair(p)?];
    while p.eat_sym(",").is_some() {
        pairs.push(parse_pair(p)?);
    }
    let description = p.eat_text();
    let mut has_block = false;
    let mut props = Vec::new();
    let mut end = description.as_ref().map_or_else(
        || pairs.last().map_or(start, |pr| pr.span.end),
        |(_, s)| s.end,
    );
    if p.eat_sym("{").is_some() {
        has_block = true;
        while !p.is_sym(0, "}") {
            props.push(parse_rel_prop(p)?);
        }
        end = p.expect_sym("}")?.end;
    }
    Ok(RelationDecl {
        name,
        pairs,
        description,
        has_block,
        props,
        span: span_join(start, end),
    })
}

fn parse_pair(p: &mut Parser<'_>) -> Result<Pair, Diag> {
    let start = p.cur_span().start;
    let from = parse_end(p)?;
    p.expect_sym("->")?;
    let to = parse_end(p)?;
    let end = to.last().map_or(start, |n| n.span.end);
    Ok(Pair {
        from,
        to,
        span: span_join(start, end),
    })
}

fn parse_end(p: &mut Parser<'_>) -> Result<Vec<NameTok>, Diag> {
    let mut out = vec![p.expect_name("a kind name or `any`")?];
    while p.eat_sym("|").is_some() {
        out.push(p.expect_name("a kind name or `any`")?);
    }
    Ok(out)
}

fn parse_rel_prop(p: &mut Parser<'_>) -> Result<RelProp, Diag> {
    if let Some(span) = p.eat_word("acyclic") {
        return Ok(RelProp::Acyclic(span));
    }
    if let Some(start) = p.eat_word("lifecycle") {
        let name = p.expect_name("a lifecycle name")?;
        return Ok(RelProp::Lifecycle(
            name.clone(),
            span_join(start.start, name.span.end),
        ));
    }
    let start = p.cur_span().start;
    let count = if p.eat_word("one").is_some() {
        CountWord::One
    } else if p.eat_word("some").is_some() {
        CountWord::Some
    } else if p.eat_word("at").is_some() {
        p.expect_word("most")?;
        p.expect_word("one")?;
        CountWord::AtMostOne
    } else {
        return Err(Diag::new(
            "syntax.expected",
            p.cur_span(),
            "expected `acyclic`, `lifecycle`, or a count (`one`, `some`, `at most one`)",
            "unexpected relation property",
        ));
    };
    let (dir, end) = if p.eat_word("source").is_some() {
        p.expect_word("per")?;
        let end = p.expect_word("target")?.end;
        (CountDir::SourcePerTarget, end)
    } else if p.eat_word("target").is_some() {
        p.expect_word("per")?;
        let end = p.expect_word("source")?.end;
        (CountDir::TargetPerSource, end)
    } else {
        return Err(Diag::new(
            "syntax.expected",
            p.cur_span(),
            "expected `target per source` or `source per target`",
            "expected count direction",
        ));
    };
    Ok(RelProp::Count {
        count,
        dir,
        span: span_join(start, end),
    })
}

pub(crate) fn parse_lifecycle(p: &mut Parser<'_>) -> Result<LifecycleDecl, Diag> {
    let start = p.expect_word("lifecycle")?.start;
    let name = p.expect_name("a lifecycle name")?;
    p.expect_sym("{")?;
    if p.is_sym(0, "}") {
        let end = p.expect_sym("}")?.end;
        return Ok(LifecycleDecl {
            name,
            starts: None,
            items: Vec::new(),
            span: span_join(start, end),
        });
    }
    if matches!(
        p.peek(0),
        Some(Token {
            val: TokVal::Text(_),
            ..
        })
    ) {
        return Err(Diag::new(
            "state.quoted",
            p.cur_span(),
            "a lifecycle names its states bare",
            "quoted state",
        )
        .with_help("planned -> active"));
    }
    p.expect_word("starts")?;
    let starts = Some(p.expect_name("a starting state name")?);
    let mut items = Vec::new();
    while !p.is_sym(0, "}") {
        items.push(parse_life_item(p)?);
    }
    let end = p.expect_sym("}")?.end;
    Ok(LifecycleDecl {
        name,
        starts,
        items,
        span: span_join(start, end),
    })
}

fn parse_life_item(p: &mut Parser<'_>) -> Result<LifeItem, Diag> {
    let start = p.cur_span().start;
    if !p.is_sym(1, "->")
        && let Some(mark) = parse_life_mark(p, start)?
    {
        return Ok(mark);
    }
    let from = p.expect_name("a state name")?;
    p.expect_sym("->")?;
    let to = p.expect_name("a state name")?;
    let after_the_fact = if p.is_word(0, "after") && p.is_word(1, "the") {
        p.expect_word("after")?;
        p.expect_word("the")?;
        p.expect_word("fact")?;
        true
    } else {
        false
    };
    let needs_gates = if p.is_word(0, "needs") && p.is_word(1, "gate") {
        p.expect_word("needs")?;
        p.expect_word("gate")?;
        p.parse_name_list("a gate id")?
    } else {
        Vec::new()
    };
    let end = needs_gates.last().map_or(to.span.end, |n| n.span.end);
    Ok(LifeItem::Change {
        from,
        to,
        after_the_fact,
        needs_gates,
        span: span_join(start, end),
    })
}

fn parse_life_mark(p: &mut Parser<'_>, start: u32) -> Result<Option<LifeItem>, Diag> {
    if p.eat_word("state").is_some() {
        let names = p.parse_name_list("a state name")?;
        let end = names.last().map_or(start, |n| n.span.end);
        return Ok(Some(LifeItem::State(names, span_join(start, end))));
    }
    if p.eat_word("final").is_some() {
        let names = p.parse_name_list("a final state name")?;
        let end = names.last().map_or(start, |n| n.span.end);
        return Ok(Some(LifeItem::Final(names, span_join(start, end))));
    }
    if p.eat_word("never").is_some() {
        let from = p.expect_name("a state name")?;
        p.expect_sym("->")?;
        let to = p.expect_name("a state name")?;
        return Ok(Some(LifeItem::Never {
            span: span_join(start, to.span.end),
            from,
            to,
        }));
    }
    if p.eat_word("through").is_some() {
        let via = p.expect_name("a state name")?;
        p.expect_sym(":")?;
        let from = p.expect_name("a state name")?;
        p.expect_sym("->")?;
        let to = p.expect_name("a state name")?;
        return Ok(Some(LifeItem::Through {
            span: span_join(start, to.span.end),
            via,
            from,
            to,
        }));
    }
    if p.is_word(0, "all") && p.is_word(1, "reach") {
        p.expect_word("all")?;
        p.expect_word("reach")?;
        let end = p.expect_word("final")?.end;
        return Ok(Some(LifeItem::AllReachFinal(span_join(start, end))));
    }
    if p.is_word(0, "reach") && p.is_word(1, "final") {
        p.expect_word("reach")?;
        p.expect_word("final")?;
        p.expect_word("from")?;
        let names = p.parse_name_list("a state name")?;
        let end = names.last().map_or(start, |n| n.span.end);
        return Ok(Some(LifeItem::ReachFinalFrom(names, span_join(start, end))));
    }
    Ok(None)
}

pub(crate) fn parse_rule(p: &mut Parser<'_>) -> Result<RuleDecl, Diag> {
    let start = p.expect_word("rule")?.start;
    let name = p.expect_name("a rule name")?;
    let description = p.eat_text();
    if !p.is_sym(0, "{") {
        return Err(Diag::new(
            "rule.form",
            p.cur_span(),
            "a rule's formula stands in braces",
            "expected `{`",
        )
        .with_help("rule same-env \"…\" { all s: service, d: s.depends-on | s.env = d.env }"));
    }
    p.expect_sym("{")?;
    let formula = parse_formula(p)?;
    let end = p.expect_sym("}")?.end;
    Ok(RuleDecl {
        name,
        description,
        formula,
        span: span_join(start, end),
    })
}

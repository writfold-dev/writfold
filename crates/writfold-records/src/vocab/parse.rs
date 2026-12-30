//! Recursive-descent parser (3-token lookahead) for `.vocab` declarations (#1815).
use super::ast::*;
use super::parse_decls::{parse_lifecycle, parse_relation, parse_rule};
use super::words::{is_formula_word, is_type_word};
use writfold_core::diag::Span;

pub(crate) struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
}

impl<'a> Parser<'a> {
    pub(crate) fn new(tokens: &'a [Token]) -> Self {
        Self { tokens, pos: 0 }
    }

    pub(crate) fn peek(&self, offset: usize) -> Option<&'a Token> {
        self.tokens.get(self.pos.saturating_add(offset))
    }

    pub(crate) fn at_end(&self) -> bool {
        self.pos >= self.tokens.len()
    }

    pub(crate) fn cur_span(&self) -> Span {
        if let Some(tok) = self.peek(0) {
            tok.span
        } else if let Some(last) = self.tokens.last() {
            Span {
                start: last.span.end,
                end: last.span.end,
            }
        } else {
            Span::new(0, 0)
        }
    }

    pub(crate) fn next(&mut self) -> Option<&'a Token> {
        let tok = self.tokens.get(self.pos)?;
        self.pos = self.pos.saturating_add(1);
        Some(tok)
    }

    pub(crate) fn is_word(&self, offset: usize, word: &str) -> bool {
        matches!(self.peek(offset), Some(Token { val: TokVal::Word(w), .. }) if w == word)
    }

    pub(crate) fn is_sym(&self, offset: usize, sym: &str) -> bool {
        matches!(self.peek(offset), Some(Token { val: TokVal::Sym(s), .. }) if *s == sym)
    }

    pub(crate) fn eat_word(&mut self, word: &str) -> Option<Span> {
        if self.is_word(0, word) {
            self.next().map(|t| t.span)
        } else {
            None
        }
    }

    pub(crate) fn eat_sym(&mut self, sym: &str) -> Option<Span> {
        if self.is_sym(0, sym) {
            self.next().map(|t| t.span)
        } else {
            None
        }
    }

    pub(crate) fn expect_word(&mut self, word: &str) -> Result<Span, Diag> {
        self.eat_word(word).ok_or_else(|| {
            Diag::new(
                "syntax.expected",
                self.cur_span(),
                format!("expected `{word}`"),
                format!("expected `{word}`"),
            )
        })
    }

    pub(crate) fn expect_sym(&mut self, sym: &str) -> Result<Span, Diag> {
        self.eat_sym(sym).ok_or_else(|| {
            Diag::new(
                "syntax.expected",
                self.cur_span(),
                format!("expected `{sym}`"),
                format!("expected `{sym}`"),
            )
        })
    }

    pub(crate) fn expect_name(&mut self, what: &str) -> Result<NameTok, Diag> {
        let Some(tok) = self.peek(0) else {
            return Err(Diag::new(
                "syntax.expected",
                self.cur_span(),
                format!("expected {what}"),
                "unexpected end of file",
            ));
        };
        match &tok.val {
            TokVal::Word(w) if !is_formula_word(w) => {
                let span = tok.span;
                let value = w.clone();
                self.pos = self.pos.saturating_add(1);
                Ok(NameTok {
                    value,
                    backtick: false,
                    span,
                })
            }
            TokVal::Word(w) => Err(Diag::new(
                "syntax.name",
                tok.span,
                format!("`{w}` is a formula keyword and cannot stand bare as {what}"),
                "reserved word",
            )
            .with_help(format!("write `` `{w}` `` in backticks"))),
            TokVal::Backtick(b) => {
                let span = tok.span;
                let value = b.clone();
                self.pos = self.pos.saturating_add(1);
                Ok(NameTok {
                    value,
                    backtick: true,
                    span,
                })
            }
            TokVal::Text(_) if what.contains("state") => Err(Diag::new(
                "state.quoted",
                tok.span,
                "a lifecycle names its states bare",
                "quoted state name",
            )
            .with_help("planned -> active")),
            _ => Err(Diag::new(
                "syntax.expected",
                tok.span,
                format!("expected {what}"),
                format!("expected {what}"),
            )),
        }
    }

    pub(crate) fn eat_text(&mut self) -> Option<(String, Span)> {
        if let Some(Token {
            val: TokVal::Text(t),
            span,
        }) = self.peek(0)
        {
            let out = (t.clone(), *span);
            self.pos = self.pos.saturating_add(1);
            Some(out)
        } else {
            None
        }
    }

    pub(crate) fn eat_int(&mut self) -> Option<(i64, Span)> {
        if let Some(Token {
            val: TokVal::Int(n),
            span,
        }) = self.peek(0)
        {
            let out = (*n, *span);
            self.pos = self.pos.saturating_add(1);
            Some(out)
        } else {
            None
        }
    }

    pub(crate) fn parse_name_list(&mut self, what: &str) -> Result<Vec<NameTok>, Diag> {
        let mut out = vec![self.expect_name(what)?];
        while self.eat_sym(",").is_some() {
            out.push(self.expect_name(what)?);
        }
        Ok(out)
    }
}

/// Parse a whole `.vocab` token stream into a lossless CST.
pub fn parse_module(tokens: &[Token], comments: Vec<Comment>) -> Result<Module, Diag> {
    let mut p = Parser::new(tokens);
    let mut decls = Vec::new();
    while !p.at_end() {
        decls.push(parse_decl(&mut p)?);
    }
    Ok(Module { decls, comments })
}

fn parse_decl(p: &mut Parser<'_>) -> Result<Decl, Diag> {
    if p.is_word(0, "sig") || p.is_word(0, "extends") {
        let span = p.cur_span();
        return Err(Diag::new(
            "word.alloy",
            span,
            "`sig` and `extends` are Alloy's words for another thing",
            "Alloy keyword",
        )
        .with_help("kind service is workload { }"));
    }
    if p.is_word(0, "abstract") || p.is_word(0, "kind") {
        return Ok(Decl::Kind(parse_kind(p)?));
    }
    if p.is_word(0, "extend") {
        return Ok(Decl::ExtendKind(parse_extend_kind(p)?));
    }
    if p.is_word(0, "relation") {
        return Ok(Decl::Relation(parse_relation(p)?));
    }
    if p.is_word(0, "lifecycle") {
        return Ok(Decl::Lifecycle(parse_lifecycle(p)?));
    }
    if p.is_word(0, "rule") {
        return Ok(Decl::Rule(parse_rule(p)?));
    }
    Err(Diag::new(
        "syntax.expected",
        p.cur_span(),
        "expected `kind`, `abstract kind`, `extend kind`, `relation`, `lifecycle`, or `rule`",
        "unexpected declaration",
    ))
}

fn parse_kind(p: &mut Parser<'_>) -> Result<KindDecl, Diag> {
    let start = p.cur_span().start;
    let is_abstract = p.eat_word("abstract").is_some();
    p.expect_word("kind")?;
    let name = p.expect_name("a kind name")?;
    if is_type_word(&name.value) {
        return Err(Diag::new(
            "syntax.name",
            name.span,
            format!("`{}` is a type word and cannot be a kind name", name.value),
            "reserved type word",
        ));
    }
    if p.is_word(0, "extends") {
        return Err(Diag::new(
            "word.alloy",
            p.cur_span(),
            "`sig` and `extends` are Alloy's words for another thing",
            "use `is`, not `extends`",
        )
        .with_help("kind service is workload { }"));
    }
    let parents = if p.eat_word("is").is_some() {
        p.parse_name_list("a parent kind name")?
    } else {
        Vec::new()
    };
    let description = p.eat_text();
    p.expect_sym("{")?;
    let mut members = Vec::new();
    while !p.is_sym(0, "}") {
        members.push(parse_member(p)?);
    }
    let end = p.expect_sym("}")?.end;
    Ok(KindDecl {
        is_abstract,
        name,
        parents,
        description,
        members,
        span: span_join(start, end),
    })
}

fn parse_extend_kind(p: &mut Parser<'_>) -> Result<ExtendKindDecl, Diag> {
    let start = p.expect_word("extend")?.start;
    p.expect_word("kind")?;
    let name = p.expect_name("a built-in kind name")?;
    p.expect_sym("{")?;
    let mut members = Vec::new();
    while !p.is_sym(0, "}") {
        members.push(parse_member(p)?);
    }
    let end = p.expect_sym("}")?.end;
    Ok(ExtendKindDecl {
        name,
        members,
        span: span_join(start, end),
    })
}

fn parse_member(p: &mut Parser<'_>) -> Result<Member, Diag> {
    let start = p.cur_span().start;
    if let Some(Token {
        val: TokVal::Word(w),
        span,
    }) = p.peek(0)
        && matches!(w.as_str(), "lone" | "one" | "some" | "set")
        && !p.is_sym(1, ":")
        && !p.is_sym(1, "?")
    {
        return Err(Diag::new(
            "field.count",
            *span,
            format!("`{w}` counts in a rule; an optional field has a `?`"),
            "invalid field modifier",
        )
        .with_help("criticality?: \"low\" | \"medium\" | \"high\""));
    }
    // Disambiguate `lifecycle <name>` vs field named `lifecycle: ...` or `lifecycle?: ...`.
    if p.is_word(0, "lifecycle") && !p.is_sym(1, ":") && !p.is_sym(1, "?") {
        p.expect_word("lifecycle")?;
        let name = p.expect_name("a lifecycle name")?;
        let end = name.span.end;
        return Ok(Member::Lifecycle {
            name,
            span: span_join(start, end),
        });
    }
    let name = p.expect_name("a field name")?;
    if p.is_sym(0, "?") || p.is_sym(0, ":") {
        let optional = p.eat_sym("?").is_some();
        p.expect_sym(":")?;
        let ty = parse_type(p)?;
        let via = if p.is_word(0, "via") && !p.is_sym(1, ":") && !p.is_sym(1, "?") {
            p.expect_word("via")?;
            Some(p.expect_name("a relation name")?)
        } else {
            None
        };
        let end = via.as_ref().map_or(p.cur_span().start, |v| v.span.end);
        Ok(Member::Field {
            name,
            optional,
            ty,
            via,
            span: span_join(start, end),
        })
    } else {
        let end = name.span.end;
        Ok(Member::Required {
            name,
            span: span_join(start, end),
        })
    }
}

fn parse_type(p: &mut Parser<'_>) -> Result<TypeExpr, Diag> {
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

//! Canonical `.vocab` formatter (`kb vocab fmt`, `#1815`): words for symbols,
//! minimal parentheses, 2-space indent, author's declaration/member order and
//! comments preserved, rule formulas wrapped after the first `|` past 100 cols.
use super::ast::*;
use super::words::{format_name, format_text};

/// Render `module` into canonical `.vocab` form, keeping comments at their positions.
pub fn render(module: &Module) -> String {
    let mut out = String::new();
    let mut c_idx = 0usize;
    for (i, decl) in module.decls.iter().enumerate() {
        let d_span = decl_span(decl);
        emit_comments_before(
            &module.comments,
            &mut c_idx,
            d_span.start,
            "",
            &mut out,
            i > 0,
        );
        if i > 0 && !out.ends_with("\n\n") {
            out.push('\n');
        }
        fmt_decl(decl, &module.comments, &mut c_idx, &mut out);
        out.push('\n');
    }
    emit_comments_before(
        &module.comments,
        &mut c_idx,
        u32::MAX,
        "",
        &mut out,
        !module.decls.is_empty(),
    );
    out
}

fn decl_span(d: &Decl) -> writfold_core::diag::Span {
    match d {
        Decl::Kind(k) => k.span,
        Decl::ExtendKind(e) => e.span,
        Decl::Relation(r) => r.span,
        Decl::Lifecycle(l) => l.span,
        Decl::Rule(r) => r.span,
    }
}

fn emit_comments_before(
    comments: &[Comment],
    idx: &mut usize,
    limit: u32,
    indent: &str,
    out: &mut String,
    blank_before: bool,
) {
    let mut emitted = false;
    while let Some(c) = comments.get(*idx) {
        if c.span.start >= limit {
            break;
        }
        if !emitted && blank_before && !out.is_empty() && !out.ends_with("\n\n") {
            out.push('\n');
        }
        out.push_str(indent);
        out.push_str(c.text.trim_end());
        out.push('\n');
        *idx = idx.saturating_add(1);
        emitted = true;
    }
}

fn fmt_names(names: &[NameTok], sep: &str) -> String {
    names
        .iter()
        .map(|n| format_name(&n.value))
        .collect::<Vec<_>>()
        .join(sep)
}

fn fmt_decl(decl: &Decl, comments: &[Comment], c_idx: &mut usize, out: &mut String) {
    match decl {
        Decl::Kind(k) => {
            if k.is_abstract {
                out.push_str("abstract ");
            }
            out.push_str("kind ");
            out.push_str(&format_name(&k.name.value));
            if !k.parents.is_empty() {
                out.push_str(" is ");
                out.push_str(&fmt_names(&k.parents, ", "));
            }
            if let Some((desc, _)) = &k.description {
                out.push(' ');
                out.push_str(&format_text(desc));
            }
            fmt_members(&k.members, k.span.end, comments, c_idx, out);
        }
        Decl::ExtendKind(e) => {
            out.push_str("extend kind ");
            out.push_str(&format_name(&e.name.value));
            fmt_members(&e.members, e.span.end, comments, c_idx, out);
        }
        Decl::Relation(r) => fmt_relation(r, comments, c_idx, out),
        Decl::Lifecycle(l) => fmt_lifecycle(l, comments, c_idx, out),
        Decl::Rule(r) => fmt_rule(r, out),
    }
}

fn fmt_members(
    members: &[Member],
    end: u32,
    comments: &[Comment],
    c_idx: &mut usize,
    out: &mut String,
) {
    let has_comments = comments.get(*c_idx).is_some_and(|c| c.span.start < end);
    if members.is_empty() && !has_comments {
        out.push_str(" {}");
        return;
    }
    out.push_str(" {\n");
    for m in members {
        let m_start = match m {
            Member::Lifecycle { span, .. }
            | Member::Field { span, .. }
            | Member::Required { span, .. } => span.start,
        };
        emit_comments_before(comments, c_idx, m_start, "  ", out, false);
        out.push_str("  ");
        match m {
            Member::Lifecycle { name, .. } => {
                out.push_str("lifecycle ");
                out.push_str(&format_name(&name.value));
            }
            Member::Required { name, .. } => {
                if matches!(name.value.as_str(), "lifecycle" | "via") {
                    out.push('`');
                    out.push_str(&name.value);
                    out.push('`');
                } else {
                    out.push_str(&format_name(&name.value));
                }
            }
            Member::Field {
                name,
                optional,
                ty,
                via,
                ..
            } => {
                out.push_str(&format_name(&name.value));
                if *optional {
                    out.push('?');
                }
                out.push_str(": ");
                out.push_str(&fmt_type(ty));
                if let Some(v) = via {
                    out.push_str(" via ");
                    out.push_str(&format_name(&v.value));
                }
            }
        }
        out.push('\n');
    }
    emit_comments_before(comments, c_idx, end, "  ", out, false);
    out.push('}');
}

fn fmt_type(ty: &TypeExpr) -> String {
    match ty {
        TypeExpr::Alts(alts) => alts.iter().map(fmt_alt).collect::<Vec<_>>().join(" | "),
        TypeExpr::List { elem, nullable, .. } => {
            let mut s = String::from("list of ");
            match elem {
                ListElem::Single(a) => s.push_str(&fmt_alt(a)),
                ListElem::Group(alts) => {
                    s.push('(');
                    s.push_str(&alts.iter().map(fmt_alt).collect::<Vec<_>>().join(" | "));
                    s.push(')');
                }
            }
            if *nullable {
                s.push_str(" | null");
            }
            s
        }
    }
}

fn fmt_alt(alt: &Alt) -> String {
    match alt {
        Alt::TextLit(t, _) => format_text(t),
        Alt::IntLit(n, _) => n.to_string(),
        Alt::Text { format: None, .. } => "text".to_owned(),
        Alt::Text {
            format: Some(f), ..
        } => format!("text({})", format_name(&f.value)),
        Alt::Int {
            min, max, has_dots, ..
        } => match (*min, *max, *has_dots) {
            (Some(lo), Some(hi), true) => format!("int {lo}..{hi}"),
            (Some(lo), None, true) => format!("int {lo}.."),
            (None, Some(hi), true) => format!("int ..{hi}"),
            _ => "int".to_owned(),
        },
        Alt::Bool(_) => "bool".to_owned(),
        Alt::Null(_) => "null".to_owned(),
        Alt::Any(_) => "any".to_owned(),
        Alt::Ref(_) => "ref".to_owned(),
        Alt::Kind(n) => format_name(&n.value),
    }
}

fn fmt_relation(r: &RelationDecl, comments: &[Comment], c_idx: &mut usize, out: &mut String) {
    out.push_str("relation ");
    out.push_str(&format_name(&r.name.value));
    out.push_str(": ");
    let pairs: Vec<String> = r
        .pairs
        .iter()
        .map(|p| {
            format!(
                "{} -> {}",
                fmt_names(&p.from, " | "),
                fmt_names(&p.to, " | ")
            )
        })
        .collect();
    out.push_str(&pairs.join(", "));
    if let Some((desc, _)) = &r.description {
        out.push(' ');
        out.push_str(&format_text(desc));
    }
    let has_comments = comments
        .get(*c_idx)
        .is_some_and(|c| c.span.start < r.span.end);
    if !r.props.is_empty() || has_comments {
        out.push_str(" {\n");
        for prop in &r.props {
            let p_start = match prop {
                RelProp::Acyclic(s) | RelProp::Lifecycle(_, s) | RelProp::Count { span: s, .. } => {
                    s.start
                }
            };
            emit_comments_before(comments, c_idx, p_start, "  ", out, false);
            out.push_str("  ");
            match prop {
                RelProp::Acyclic(_) => out.push_str("acyclic"),
                RelProp::Lifecycle(l, _) => {
                    out.push_str("lifecycle ");
                    out.push_str(&format_name(&l.value));
                }
                RelProp::Count { count, dir, .. } => {
                    let c = match count {
                        CountWord::One => "one",
                        CountWord::Some => "some",
                        CountWord::AtMostOne => "at most one",
                    };
                    let d = match dir {
                        CountDir::TargetPerSource => "target per source",
                        CountDir::SourcePerTarget => "source per target",
                    };
                    out.push_str(c);
                    out.push(' ');
                    out.push_str(d);
                }
            }
            out.push('\n');
        }
        emit_comments_before(comments, c_idx, r.span.end, "  ", out, false);
        out.push('}');
    }
}

fn fmt_lifecycle(l: &LifecycleDecl, comments: &[Comment], c_idx: &mut usize, out: &mut String) {
    out.push_str("lifecycle ");
    out.push_str(&format_name(&l.name.value));
    let Some(starts) = &l.starts else {
        out.push_str(" {}");
        return;
    };
    out.push_str(" {\n");
    emit_comments_before(comments, c_idx, starts.span.start, "  ", out, false);
    out.push_str("  starts ");
    out.push_str(&format_name(&starts.value));
    out.push('\n');
    for item in &l.items {
        let i_start = match item {
            LifeItem::Change { span, .. }
            | LifeItem::State(_, span)
            | LifeItem::Final(_, span)
            | LifeItem::Never { span, .. }
            | LifeItem::Through { span, .. }
            | LifeItem::AllReachFinal(span)
            | LifeItem::ReachFinalFrom(_, span) => span.start,
        };
        emit_comments_before(comments, c_idx, i_start, "  ", out, false);
        out.push_str("  ");
        fmt_life_item(item, out);
        out.push('\n');
    }
    emit_comments_before(comments, c_idx, l.span.end, "  ", out, false);
    out.push('}');
}

fn fmt_life_item(item: &LifeItem, out: &mut String) {
    match item {
        LifeItem::Change {
            from,
            to,
            after_the_fact,
            needs_gates,
            ..
        } => {
            out.push_str(&format_name(&from.value));
            out.push_str(" -> ");
            out.push_str(&format_name(&to.value));
            if *after_the_fact {
                out.push_str(" after the fact");
            }
            if !needs_gates.is_empty() {
                out.push_str(" needs gate ");
                out.push_str(&fmt_names(needs_gates, ", "));
            }
        }
        LifeItem::State(ns, _) => {
            out.push_str("state ");
            out.push_str(&fmt_names(ns, ", "));
        }
        LifeItem::Final(ns, _) => {
            out.push_str("final ");
            out.push_str(&fmt_names(ns, ", "));
        }
        LifeItem::Never { from, to, .. } => {
            out.push_str("never ");
            out.push_str(&format_name(&from.value));
            out.push_str(" -> ");
            out.push_str(&format_name(&to.value));
        }
        LifeItem::Through { via, from, to, .. } => {
            out.push_str("through ");
            out.push_str(&format_name(&via.value));
            out.push_str(": ");
            out.push_str(&format_name(&from.value));
            out.push_str(" -> ");
            out.push_str(&format_name(&to.value));
        }
        LifeItem::AllReachFinal(_) => out.push_str("all reach final"),
        LifeItem::ReachFinalFrom(ns, _) => {
            out.push_str("reach final from ");
            out.push_str(&fmt_names(ns, ", "));
        }
    }
}

fn fmt_rule(r: &RuleDecl, out: &mut String) {
    out.push_str("rule ");
    out.push_str(&format_name(&r.name.value));
    if let Some((desc, _)) = &r.description {
        out.push(' ');
        out.push_str(&format_text(desc));
    }
    let body = fmt_formula(&r.formula, 0, false);
    out.push_str(" {\n  ");
    if body.len().saturating_add(2) > 100
        && let Some((head, rest)) = body.split_once(" | ")
    {
        out.push_str(head);
        out.push_str(" |\n    ");
        out.push_str(rest);
    } else {
        out.push_str(&body);
    }
    out.push_str("\n}");
}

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
                .map(|j| {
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
                })
                .collect::<Vec<_>>()
                .join(" & ")
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

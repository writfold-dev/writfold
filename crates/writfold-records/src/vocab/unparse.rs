//! Lossless token unparser (`unparse`, step 5 of `#1815`).
use super::ast::*;

/// Emit the exact token sequence encoded by `module`.
pub fn unparse(module: &Module) -> Vec<TokVal> {
    let mut out = Vec::new();
    for decl in &module.decls {
        unparse_decl(decl, &mut out);
    }
    out
}

fn push_word(out: &mut Vec<TokVal>, w: &str) {
    out.push(TokVal::Word(w.to_owned()));
}

fn push_names(out: &mut Vec<TokVal>, names: &[NameTok], sep: &'static str) {
    for (i, n) in names.iter().enumerate() {
        if i > 0 {
            out.push(TokVal::Sym(sep));
        }
        out.push(n.tok_val());
    }
}

fn unparse_decl(decl: &Decl, out: &mut Vec<TokVal>) {
    match decl {
        Decl::Kind(k) => {
            if k.is_abstract {
                push_word(out, "abstract");
            }
            push_word(out, "kind");
            out.push(k.name.tok_val());
            if !k.parents.is_empty() {
                push_word(out, "is");
                push_names(out, &k.parents, ",");
            }
            if let Some((desc, _)) = &k.description {
                out.push(TokVal::Text(desc.clone()));
            }
            out.push(TokVal::Sym("{"));
            for m in &k.members {
                unparse_member(m, out);
            }
            out.push(TokVal::Sym("}"));
        }
        Decl::ExtendKind(e) => {
            push_word(out, "extend");
            push_word(out, "kind");
            out.push(e.name.tok_val());
            out.push(TokVal::Sym("{"));
            for m in &e.members {
                unparse_member(m, out);
            }
            out.push(TokVal::Sym("}"));
        }
        Decl::Relation(r) => unparse_relation(r, out),
        Decl::Lifecycle(l) => unparse_lifecycle(l, out),
        Decl::Rule(r) => {
            push_word(out, "rule");
            out.push(r.name.tok_val());
            if let Some((desc, _)) = &r.description {
                out.push(TokVal::Text(desc.clone()));
            }
            out.push(TokVal::Sym("{"));
            unparse_formula(&r.formula, out);
            out.push(TokVal::Sym("}"));
        }
    }
}

fn unparse_member(m: &Member, out: &mut Vec<TokVal>) {
    match m {
        Member::Lifecycle { name, .. } => {
            push_word(out, "lifecycle");
            out.push(name.tok_val());
        }
        Member::Required { name, .. } => out.push(name.tok_val()),
        Member::Field {
            name,
            optional,
            ty,
            via,
            ..
        } => {
            out.push(name.tok_val());
            if *optional {
                out.push(TokVal::Sym("?"));
            }
            out.push(TokVal::Sym(":"));
            unparse_type(ty, out);
            if let Some(v) = via {
                push_word(out, "via");
                out.push(v.tok_val());
            }
        }
    }
}

fn unparse_type(ty: &TypeExpr, out: &mut Vec<TokVal>) {
    match ty {
        TypeExpr::Alts(alts) => {
            for (i, a) in alts.iter().enumerate() {
                if i > 0 {
                    out.push(TokVal::Sym("|"));
                }
                unparse_alt(a, out);
            }
        }
        TypeExpr::List { elem, nullable, .. } => {
            push_word(out, "list");
            push_word(out, "of");
            match elem {
                ListElem::Single(a) => unparse_alt(a, out),
                ListElem::Group(alts) => {
                    out.push(TokVal::Sym("("));
                    for (i, a) in alts.iter().enumerate() {
                        if i > 0 {
                            out.push(TokVal::Sym("|"));
                        }
                        unparse_alt(a, out);
                    }
                    out.push(TokVal::Sym(")"));
                }
            }
            if *nullable {
                out.push(TokVal::Sym("|"));
                push_word(out, "null");
            }
        }
    }
}

fn unparse_alt(alt: &Alt, out: &mut Vec<TokVal>) {
    match alt {
        Alt::TextLit(t, _) => out.push(TokVal::Text(t.clone())),
        Alt::IntLit(n, _) => out.push(TokVal::Int(*n)),
        Alt::Text { format, .. } => {
            push_word(out, "text");
            if let Some(f) = format {
                out.push(TokVal::Sym("("));
                out.push(f.tok_val());
                out.push(TokVal::Sym(")"));
            }
        }
        Alt::Int {
            min, max, has_dots, ..
        } => {
            push_word(out, "int");
            if let Some(lo) = min {
                out.push(TokVal::Int(*lo));
            }
            if *has_dots {
                out.push(TokVal::Sym(".."));
            }
            if let Some(hi) = max {
                out.push(TokVal::Int(*hi));
            }
        }
        Alt::Bool(_) => push_word(out, "bool"),
        Alt::Null(_) => push_word(out, "null"),
        Alt::Any(_) => push_word(out, "any"),
        Alt::Ref(_) => push_word(out, "ref"),
        Alt::Kind(n) => out.push(n.tok_val()),
    }
}

fn unparse_relation(r: &RelationDecl, out: &mut Vec<TokVal>) {
    push_word(out, "relation");
    out.push(r.name.tok_val());
    out.push(TokVal::Sym(":"));
    for (i, pair) in r.pairs.iter().enumerate() {
        if i > 0 {
            out.push(TokVal::Sym(","));
        }
        push_names(out, &pair.from, "|");
        out.push(TokVal::Sym("->"));
        push_names(out, &pair.to, "|");
    }
    if let Some((desc, _)) = &r.description {
        out.push(TokVal::Text(desc.clone()));
    }
    if r.has_block {
        out.push(TokVal::Sym("{"));
        for prop in &r.props {
            unparse_rel_prop(prop, out);
        }
        out.push(TokVal::Sym("}"));
    }
}

fn unparse_rel_prop(prop: &RelProp, out: &mut Vec<TokVal>) {
    match prop {
        RelProp::Acyclic(_) => push_word(out, "acyclic"),
        RelProp::Lifecycle(l, _) => {
            push_word(out, "lifecycle");
            out.push(l.tok_val());
        }
        RelProp::Count { count, dir, .. } => {
            match count {
                CountWord::One => push_word(out, "one"),
                CountWord::Some => push_word(out, "some"),
                CountWord::AtMostOne => {
                    push_word(out, "at");
                    push_word(out, "most");
                    push_word(out, "one");
                }
            }
            match dir {
                CountDir::TargetPerSource => {
                    push_word(out, "target");
                    push_word(out, "per");
                    push_word(out, "source");
                }
                CountDir::SourcePerTarget => {
                    push_word(out, "source");
                    push_word(out, "per");
                    push_word(out, "target");
                }
            }
        }
    }
}

fn unparse_lifecycle(l: &LifecycleDecl, out: &mut Vec<TokVal>) {
    push_word(out, "lifecycle");
    out.push(l.name.tok_val());
    out.push(TokVal::Sym("{"));
    if let Some(s) = &l.starts {
        push_word(out, "starts");
        out.push(s.tok_val());
    }
    for item in &l.items {
        unparse_life_item(item, out);
    }
    out.push(TokVal::Sym("}"));
}

fn unparse_life_item(item: &LifeItem, out: &mut Vec<TokVal>) {
    match item {
        LifeItem::Change {
            from,
            to,
            after_the_fact,
            needs_gates,
            ..
        } => {
            out.push(from.tok_val());
            out.push(TokVal::Sym("->"));
            out.push(to.tok_val());
            if *after_the_fact {
                push_word(out, "after");
                push_word(out, "the");
                push_word(out, "fact");
            }
            if !needs_gates.is_empty() {
                push_word(out, "needs");
                push_word(out, "gate");
                push_names(out, needs_gates, ",");
            }
        }
        LifeItem::State(ns, _) => {
            push_word(out, "state");
            push_names(out, ns, ",");
        }
        LifeItem::Final(ns, _) => {
            push_word(out, "final");
            push_names(out, ns, ",");
        }
        LifeItem::Never { from, to, .. } => {
            push_word(out, "never");
            out.push(from.tok_val());
            out.push(TokVal::Sym("->"));
            out.push(to.tok_val());
        }
        LifeItem::Through { via, from, to, .. } => {
            push_word(out, "through");
            out.push(via.tok_val());
            out.push(TokVal::Sym(":"));
            out.push(from.tok_val());
            out.push(TokVal::Sym("->"));
            out.push(to.tok_val());
        }
        LifeItem::AllReachFinal(_) => {
            push_word(out, "all");
            push_word(out, "reach");
            push_word(out, "final");
        }
        LifeItem::ReachFinalFrom(ns, _) => {
            push_word(out, "reach");
            push_word(out, "final");
            push_word(out, "from");
            push_names(out, ns, ",");
        }
    }
}

fn unparse_formula(f: &Formula, out: &mut Vec<TokVal>) {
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
        } => {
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
        } => {
            unparse_operand(left, out);
            if *negated {
                match *neg_spelling {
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
        for (j, join) in inter.joins.iter().enumerate() {
            if j > 0 {
                out.push(TokVal::Sym("&"));
            }
            match &join.head {
                JoinHead::Name(n) => out.push(n.tok_val()),
                JoinHead::Text(t, _) => out.push(TokVal::Text(t.clone())),
            }
            for step in &join.steps {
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
        }
    }
}

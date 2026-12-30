//! Trusted grammar predicate (`shaped`, step 4 of `#1815`).
//! Verifies every grammar invariant node-by-node with zero search or lookahead.
use super::ast::*;
use super::words::{is_backtick_name, is_bare_name, is_type_word};

/// Verify that `module` is a valid tree of the `.vocab` grammar.
pub fn shaped(module: &Module) -> Result<(), String> {
    for decl in &module.decls {
        shaped_decl(decl)?;
    }
    Ok(())
}

fn check_name(n: &NameTok) -> Result<(), String> {
    let ok = if n.backtick {
        is_backtick_name(&n.value)
    } else {
        is_bare_name(&n.value)
    };
    if ok {
        Ok(())
    } else {
        Err(format!("malformed name `{}`", n.value))
    }
}

fn shaped_decl(decl: &Decl) -> Result<(), String> {
    match decl {
        Decl::Kind(k) => {
            check_name(&k.name)?;
            if is_type_word(&k.name.value) {
                return Err(format!("kind name `{}` is a type word", k.name.value));
            }
            for p in &k.parents {
                check_name(p)?;
            }
            for m in &k.members {
                shaped_member(m)?;
            }
            Ok(())
        }
        Decl::ExtendKind(e) => {
            check_name(&e.name)?;
            for m in &e.members {
                shaped_member(m)?;
            }
            Ok(())
        }
        Decl::Relation(r) => shaped_relation(r),
        Decl::Lifecycle(l) => shaped_lifecycle(l),
        Decl::Rule(r) => {
            check_name(&r.name)?;
            shaped_formula(&r.formula, Level::Or, false)
        }
    }
}

fn shaped_relation(r: &RelationDecl) -> Result<(), String> {
    check_name(&r.name)?;
    if r.pairs.is_empty() {
        return Err("relation has no pairs".into());
    }
    for pair in &r.pairs {
        if pair.from.is_empty() || pair.to.is_empty() {
            return Err("relation pair has empty end".into());
        }
        for n in pair.from.iter().chain(&pair.to) {
            check_name(n)?;
        }
    }
    if !r.has_block && !r.props.is_empty() {
        return Err("relation properties without braces".into());
    }
    for prop in &r.props {
        if let RelProp::Lifecycle(l, _) = prop {
            check_name(l)?;
        }
    }
    Ok(())
}

fn shaped_lifecycle(l: &LifecycleDecl) -> Result<(), String> {
    check_name(&l.name)?;
    if l.starts.is_none() && !l.items.is_empty() {
        return Err("lifecycle items without `starts`".into());
    }
    if let Some(s) = &l.starts {
        check_name(s)?;
    }
    for item in &l.items {
        shaped_life_item(item)?;
    }
    Ok(())
}

fn shaped_member(m: &Member) -> Result<(), String> {
    match m {
        Member::Lifecycle { name, .. } | Member::Required { name, .. } => check_name(name),
        Member::Field { name, ty, via, .. } => {
            check_name(name)?;
            shaped_type(ty)?;
            if let Some(v) = via {
                check_name(v)?;
            }
            Ok(())
        }
    }
}

fn shaped_type(ty: &TypeExpr) -> Result<(), String> {
    match ty {
        TypeExpr::Alts(alts) => {
            if alts.is_empty() {
                return Err("empty field type".into());
            }
            for a in alts {
                shaped_alt(a)?;
            }
            Ok(())
        }
        TypeExpr::List { elem, .. } => match elem {
            ListElem::Single(a) => shaped_alt(a),
            ListElem::Group(alts) => {
                if alts.is_empty() {
                    return Err("empty list element group".into());
                }
                for a in alts {
                    shaped_alt(a)?;
                }
                Ok(())
            }
        },
    }
}

fn shaped_alt(alt: &Alt) -> Result<(), String> {
    match alt {
        Alt::Text {
            format: Some(f), ..
        } => check_name(f),
        Alt::Int {
            min: None,
            max: None,
            has_dots: true,
            ..
        } => Err("`int ..` has neither bound".into()),
        Alt::Int {
            min: Some(_),
            has_dots: false,
            ..
        }
        | Alt::Int {
            max: Some(_),
            has_dots: false,
            ..
        } => Err("integer bound without `..`".into()),
        Alt::Kind(n) => check_name(n),
        _ => Ok(()),
    }
}

fn shaped_life_item(item: &LifeItem) -> Result<(), String> {
    match item {
        LifeItem::Change {
            from,
            to,
            needs_gates,
            ..
        } => {
            check_name(from)?;
            check_name(to)?;
            for g in needs_gates {
                check_name(g)?;
            }
            Ok(())
        }
        LifeItem::State(ns, _) | LifeItem::Final(ns, _) | LifeItem::ReachFinalFrom(ns, _) => {
            if ns.is_empty() {
                return Err("empty state list".into());
            }
            for n in ns {
                check_name(n)?;
            }
            Ok(())
        }
        LifeItem::Never { from, to, .. } => {
            check_name(from)?;
            check_name(to)
        }
        LifeItem::Through { via, from, to, .. } => {
            check_name(via)?;
            check_name(from)?;
            check_name(to)
        }
        LifeItem::AllReachFinal(_) => Ok(()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Level {
    Or,
    Iff,
    Imp,
    And,
    Neg,
}

fn shaped_formula(f: &Formula, level: Level, closed: bool) -> Result<(), String> {
    match f {
        Formula::Bin {
            op,
            spelling,
            left,
            right,
            ..
        } => shaped_bin(*op, spelling, left, right, level, closed),
        Formula::Not {
            spelling, inner, ..
        } => {
            if !matches!(*spelling, "not" | "!") {
                return Err("invalid negation spelling".into());
            }
            shaped_formula(inner, Level::Neg, closed)
        }
        Formula::Quant { vars, body, .. } => {
            if closed {
                return Err("unbracketed quantifier on left side of binary connective".into());
            }
            if vars.is_empty() {
                return Err("quantifier has no variables".into());
            }
            for v in vars {
                if v.names.is_empty() {
                    return Err("quantifier variable declaration is empty".into());
                }
                for n in &v.names {
                    check_name(n)?;
                }
                shaped_set(&v.set)?;
            }
            shaped_formula(body, Level::Or, false)
        }
        Formula::Paren { inner, .. } => shaped_formula(inner, Level::Or, false),
        Formula::SetTest { set, .. } => shaped_set(set),
        Formula::In { left, right, .. } => {
            shaped_operand(left)?;
            shaped_set(right)
        }
        Formula::Cmp { left, right, .. } => {
            shaped_operand(left)?;
            shaped_operand(right)
        }
    }
}

fn shaped_bin(
    op: BinOp,
    spelling: &str,
    left: &Formula,
    right: &Formula,
    level: Level,
    closed: bool,
) -> Result<(), String> {
    let (my_level, right_level, ok_spell) = match op {
        BinOp::Or => (Level::Or, Level::Iff, matches!(spelling, "or" | "||")),
        BinOp::Iff => (Level::Iff, Level::Imp, matches!(spelling, "iff" | "<=>")),
        BinOp::Implies => (Level::Imp, Level::Imp, matches!(spelling, "implies" | "=>")),
        BinOp::And => (Level::And, Level::Neg, matches!(spelling, "and" | "&&")),
    };
    let left_level = match op {
        BinOp::Implies => Level::And,
        _ => my_level,
    };
    if level > my_level || !ok_spell {
        return Err("binary connective at invalid precedence level".into());
    }
    shaped_formula(left, left_level, true)?;
    shaped_formula(right, right_level, closed)
}

fn shaped_operand(op: &Operand) -> Result<(), String> {
    match op {
        Operand::Set(s) => shaped_set(s),
        Operand::Int(_, _) | Operand::Bool(_, _) => Ok(()),
    }
}

fn shaped_set(s: &SetExpr) -> Result<(), String> {
    if s.terms.is_empty() {
        return Err("empty set union".into());
    }
    for inter in &s.terms {
        if inter.joins.is_empty() {
            return Err("empty set intersection".into());
        }
        for join in &inter.joins {
            if let JoinHead::Name(n) = &join.head {
                check_name(n)?;
            }
            for step in &join.steps {
                check_name(&step.name)?;
                if let Some(nt) = &step.not_through {
                    if !step.closure {
                        return Err("`not through` without `^`".into());
                    }
                    check_name(nt)?;
                }
            }
        }
    }
    Ok(())
}

//! Lowering checked `.vocab` CST declarations into `writfold-kb`'s `Kind`,
//! `Relation`, `Lifecycle`, and `RuleDecl` records (#1815).
use super::lower_vocab_field::lower_field;
pub(super) use super::lower_vocab_life::lower_lifecycle;
use super::{Decl, EachFrom, FieldDecl, Kind, Pairs, Relation, RuleDecl, Words};
use crate::defs::{Sink, Spanned};
use std::collections::BTreeSet;
use writfold_records::vocab::ast::{
    self, Alt, CountDir, CountWord, ExtendKindDecl, KindDecl, Member, NameTok, RelProp,
    RelationDecl, TypeExpr,
};
use writfold_sources::diag::{Report, Span};

pub(super) fn line_of(text: &str, offset: u32) -> u32 {
    let at = usize::try_from(offset)
        .unwrap_or(text.len())
        .min(text.len());
    let before = text.get(..at).unwrap_or("");
    u32::try_from(before.matches('\n').count() + 1).unwrap_or(u32::MAX)
}

pub(super) fn diag_report(shown: &str, text: &str, d: ast::Diag) -> Report {
    let mut sink = Sink::new(shown, text);
    let diag = sink.error(d.code, Some(d.span), d.message);
    diag.label(&d.label);
    if let Some(help) = d.help {
        diag.help(help);
    }
    sink.report()
}

pub(super) fn err(
    shown: &str,
    code: &'static str,
    span: Span,
    msg: impl Into<String>,
    label: &str,
) -> Report {
    let mut sink = Sink::new(shown, "");
    sink.error(code, Some(span), msg.into()).label(label);
    sink.report()
}

pub(super) fn lower_kind(k: &KindDecl, shown: &str, text: &str) -> Result<Kind, Report> {
    let (lifecycle, lifecycle_at, required, required_at, fields) =
        lower_members(&k.members, shown, text)?;
    Ok(Kind {
        name: k.name.value.clone(),
        description: k
            .description
            .as_ref()
            .map(|(d, _)| d.clone())
            .unwrap_or_default(),
        is_abstract: k.is_abstract,
        is_extend: false,
        lifecycle,
        lifecycle_at,
        is_a: k
            .parents
            .iter()
            .map(|p| Spanned {
                value: p.value.clone(),
                span: p.span,
            })
            .collect(),
        required,
        required_at,
        fields,
        at: Decl {
            path: shown.to_owned(),
            line: line_of(text, k.name.span.start),
        },
    })
}

pub(super) fn lower_extend_kind(
    e: &ExtendKindDecl,
    shown: &str,
    text: &str,
) -> Result<Kind, Report> {
    let (lifecycle, lifecycle_at, required, required_at, fields) =
        lower_members(&e.members, shown, text)?;
    Ok(Kind {
        name: e.name.value.clone(),
        description: String::new(),
        is_abstract: false,
        is_extend: true,
        lifecycle,
        lifecycle_at,
        is_a: Vec::new(),
        required,
        required_at,
        fields,
        at: Decl {
            path: shown.to_owned(),
            line: line_of(text, e.name.span.start),
        },
    })
}

type LoweredMembers = (
    Option<String>,
    Option<Span>,
    Vec<String>,
    Vec<Span>,
    Vec<FieldDecl>,
);

fn lower_members(members: &[Member], shown: &str, text: &str) -> Result<LoweredMembers, Report> {
    let mut lifecycle = None;
    let mut lifecycle_at = None;
    let mut required = Vec::new();
    let mut required_at = Vec::new();
    let mut fields = Vec::new();
    let mut seen_fields = BTreeSet::new();
    for m in members {
        match m {
            Member::Lifecycle { name, span } => {
                if lifecycle.is_some() {
                    return Err(err(
                        shown,
                        "key.twice",
                        *span,
                        "lifecycle is given twice on this kind",
                        "duplicate lifecycle",
                    ));
                }
                lifecycle = Some(name.value.clone());
                lifecycle_at = Some(name.span);
            }
            Member::Required { name, span } => {
                if !required.contains(&name.value) {
                    required.push(name.value.clone());
                    required_at.push(*span);
                }
            }
            Member::Field {
                name,
                optional,
                ty,
                via,
                span,
            } => {
                if !seen_fields.insert(name.value.clone()) {
                    return Err(err(
                        shown,
                        "key.twice",
                        name.span,
                        format!("field `{}` is given twice", name.value),
                        "duplicate field",
                    ));
                }
                if !optional && !required.contains(&name.value) {
                    required.push(name.value.clone());
                    required_at.push(name.span);
                }
                let is_any = matches!(
                    ty,
                    TypeExpr::Alts(alts)
                        if alts.len() == 1 && matches!(alts.first(), Some(Alt::Any(_)))
                );
                if is_any {
                    if via.is_some() {
                        return Err(err(
                            shown,
                            "value.form",
                            *span,
                            "`via` requires a reference field type",
                            "cannot attach `via` to `any`",
                        ));
                    }
                    continue;
                }
                fields.push(lower_field(name, ty, via.as_ref(), *span, shown, text)?);
            }
        }
    }
    Ok((lifecycle, lifecycle_at, required, required_at, fields))
}

pub(super) fn lower_relation(
    r: &RelationDecl,
    shown: &str,
    text: &str,
) -> Result<Relation, Report> {
    let (from, to, pairs) = lower_rel_ends(&r.pairs, text);
    let mut lifecycle = None;
    let mut lifecycle_at = None;
    let mut each_from = None;
    let mut each_to = None;
    let mut acyclic = None;
    for prop in &r.props {
        match prop {
            RelProp::Acyclic(sp) => acyclic = Some(*sp),
            RelProp::Lifecycle(l, _) => {
                lifecycle = Some(l.value.clone());
                lifecycle_at = Some(l.span);
            }
            RelProp::Count { count, dir, span } => {
                let c = match count {
                    CountWord::One => EachFrom::One,
                    CountWord::Some => EachFrom::Some,
                    CountWord::AtMostOne => EachFrom::AtMostOne,
                };
                match dir {
                    CountDir::TargetPerSource => {
                        each_from = Some(Spanned {
                            value: c,
                            span: *span,
                        });
                    }
                    CountDir::SourcePerTarget => {
                        each_to = Some(Spanned {
                            value: c,
                            span: *span,
                        });
                    }
                }
            }
        }
    }
    Ok(Relation {
        name: r.name.value.clone(),
        description: r
            .description
            .as_ref()
            .map(|(d, _)| d.clone())
            .unwrap_or_default(),
        from,
        to,
        pairs,
        lifecycle,
        lifecycle_at,
        each_from,
        each_to,
        acyclic,
        at: Decl {
            path: shown.to_owned(),
            line: line_of(text, r.name.span.start),
        },
    })
}

fn lower_rel_ends(
    rel_pairs: &[ast::Pair],
    text: &str,
) -> (Option<Words>, Option<Words>, Option<Pairs>) {
    if rel_pairs.len() == 1
        && let Some(only) = rel_pairs.first()
    {
        return (lower_end(&only.from, text), lower_end(&only.to, text), None);
    }
    let mut list = Vec::new();
    let mut left_words = Vec::new();
    let mut left_spans = Vec::new();
    let mut right_words = Vec::new();
    let mut right_spans = Vec::new();
    for p in rel_pairs {
        for a in &p.from {
            if !left_words.contains(&a.value) {
                left_words.push(a.value.clone());
                left_spans.push(a.span);
            }
            for b in &p.to {
                if !right_words.contains(&b.value) {
                    right_words.push(b.value.clone());
                    right_spans.push(b.span);
                }
                list.push((a.value.clone(), b.value.clone()));
            }
        }
    }
    let line = rel_pairs.first().map_or(1, |p| line_of(text, p.span.start));
    let pairs = Pairs {
        list,
        line,
        left: Words {
            words: left_words,
            line,
            spans: left_spans,
        },
        right: Words {
            words: right_words,
            line,
            spans: right_spans,
        },
    };
    (None, None, Some(pairs))
}

fn lower_end(names: &[NameTok], text: &str) -> Option<Words> {
    if names.len() == 1 && names.first().is_some_and(|n| n.value == "any") {
        return None;
    }
    let line = names.first().map_or(1, |n| line_of(text, n.span.start));
    Some(Words {
        words: names.iter().map(|n| n.value.clone()).collect(),
        line,
        spans: names.iter().map(|n| n.span).collect(),
    })
}

pub(super) fn lower_rule(r: &ast::RuleDecl, shown: &str, text: &str) -> RuleDecl {
    RuleDecl {
        name: r.name.value.clone(),
        description: r
            .description
            .as_ref()
            .map(|(d, _)| d.clone())
            .unwrap_or_default(),
        formula: r.formula.clone(),
        at: Decl {
            path: shown.to_owned(),
            line: line_of(text, r.name.span.start),
        },
        span: r.span,
    }
}

//! Field and type-alternative lowering for `.vocab` CST declarations (#1815).
use super::lower_vocab::{err, line_of};
use super::{Allowed, FieldDecl, FieldType, Format, Words};
use crate::defs::Spanned;
use writfold_records::vocab::ast::{Alt, ListElem, NameTok, TypeExpr};
use writfold_sources::diag::{Report, Span};

pub(super) fn lower_field(
    name: &NameTok,
    ty: &TypeExpr,
    via: Option<&NameTok>,
    span: Span,
    shown: &str,
    text: &str,
) -> Result<FieldDecl, Report> {
    let via_sp = via.map(|v| Spanned {
        value: v.value.clone(),
        span: v.span,
    });
    match ty {
        TypeExpr::List {
            elem,
            nullable,
            span: lspan,
        } => {
            if via.is_some() {
                return Err(err(
                    shown,
                    "value.form",
                    *lspan,
                    "`via` applies only to single-valued reference fields",
                    "not allowed on list",
                ));
            }
            let alts = match elem {
                ListElem::Single(a) => std::slice::from_ref(a),
                ListElem::Group(gs) => gs.as_slice(),
            };
            let mut inner = lower_alts(name, alts, span, shown, text)?;
            inner.items = Some(inner.ty);
            inner.ty = Spanned {
                value: FieldType::List,
                span: *lspan,
            };
            if *nullable {
                inner.nullable = Some(*lspan);
            }
            Ok(inner)
        }
        TypeExpr::Alts(alts) => {
            let mut f = lower_alts(name, alts, span, shown, text)?;
            if via_sp.is_some() && f.ty.value != FieldType::Ref {
                return Err(err(
                    shown,
                    "value.form",
                    span,
                    "`via` requires a reference field (kind name or `ref`)",
                    "not a ref field",
                ));
            }
            f.via = via_sp;
            Ok(f)
        }
    }
}

fn lower_alts(
    name: &NameTok,
    alts: &[Alt],
    header: Span,
    shown: &str,
    text: &str,
) -> Result<FieldDecl, Report> {
    let mut nullable = None;
    let mut rest: Vec<&Alt> = Vec::new();
    for a in alts {
        if let Alt::Null(sp) = a {
            nullable = Some(*sp);
        } else {
            rest.push(a);
        }
    }
    let Some(&first) = rest.first() else {
        return Err(err(
            shown,
            "value.form",
            header,
            "a field type cannot be `null` alone",
            "missing base type",
        ));
    };
    let mut decl = base_decl(name, header, nullable);
    if fill_enum_or_refs(&mut decl, &rest, header, text) {
        return Ok(decl);
    }
    if rest.len() > 1 {
        return Err(err(
            shown,
            "value.form",
            header,
            "cannot mix incompatible alternatives in a field type",
            "mixed field type",
        ));
    }
    fill_single_alt(&mut decl, first, header, shown)?;
    Ok(decl)
}

fn base_decl(name: &NameTok, header: Span, nullable: Option<Span>) -> FieldDecl {
    FieldDecl {
        key: Spanned {
            value: name.value.clone(),
            span: name.span,
        },
        header,
        ty: Spanned {
            value: FieldType::String,
            span: header,
        },
        minimum: None,
        maximum: None,
        allowed: None,
        format: None,
        nullable,
        items: None,
        to: None,
        via: None,
    }
}

fn fill_enum_or_refs(decl: &mut FieldDecl, rest: &[&Alt], header: Span, text: &str) -> bool {
    if rest.iter().all(|a| matches!(a, Alt::TextLit(_, _))) {
        decl.ty = Spanned {
            value: FieldType::String,
            span: header,
        };
        decl.allowed = Some(
            rest.iter()
                .filter_map(|a| match a {
                    Alt::TextLit(s, sp) => Some(Spanned {
                        value: Allowed::Text(s.clone()),
                        span: *sp,
                    }),
                    _ => None,
                })
                .collect(),
        );
        return true;
    }
    if rest.iter().all(|a| matches!(a, Alt::IntLit(_, _))) {
        decl.ty = Spanned {
            value: FieldType::Integer,
            span: header,
        };
        decl.allowed = Some(
            rest.iter()
                .filter_map(|a| match a {
                    Alt::IntLit(n, sp) => Some(Spanned {
                        value: Allowed::Int(*n),
                        span: *sp,
                    }),
                    _ => None,
                })
                .collect(),
        );
        return true;
    }
    if rest.iter().all(|a| matches!(a, Alt::Kind(_))) {
        decl.ty = Spanned {
            value: FieldType::Ref,
            span: header,
        };
        let words: Vec<String> = rest
            .iter()
            .filter_map(|a| match a {
                Alt::Kind(n) => Some(n.value.clone()),
                _ => None,
            })
            .collect();
        let spans: Vec<Span> = rest
            .iter()
            .filter_map(|a| match a {
                Alt::Kind(n) => Some(n.span),
                _ => None,
            })
            .collect();
        decl.to = Some(Words {
            words,
            line: line_of(text, header.start),
            spans,
        });
        return true;
    }
    false
}

fn fill_single_alt(
    decl: &mut FieldDecl,
    first: &Alt,
    header: Span,
    shown: &str,
) -> Result<(), Report> {
    match first {
        Alt::Text { format, span } => {
            decl.ty = Spanned {
                value: FieldType::String,
                span: *span,
            };
            if let Some(fmt_tok) = format {
                let Some(f) = Format::of(&fmt_tok.value) else {
                    return Err(err(
                        shown,
                        "value.unknown",
                        fmt_tok.span,
                        format!("unknown text format `{}`", fmt_tok.value),
                        "expected date, datetime, or duration",
                    ));
                };
                decl.format = Some(Spanned {
                    value: f,
                    span: fmt_tok.span,
                });
            }
        }
        Alt::Int { min, max, span, .. } => {
            decl.ty = Spanned {
                value: FieldType::Integer,
                span: *span,
            };
            decl.minimum = min.map(|v| Spanned {
                value: v,
                span: *span,
            });
            decl.maximum = max.map(|v| Spanned {
                value: v,
                span: *span,
            });
        }
        Alt::Bool(sp) => {
            decl.ty = Spanned {
                value: FieldType::Boolean,
                span: *sp,
            };
        }
        Alt::Ref(sp) => {
            decl.ty = Spanned {
                value: FieldType::Ref,
                span: *sp,
            };
        }
        _ => {
            return Err(err(
                shown,
                "value.form",
                header,
                "unsupported field type",
                "bad field type",
            ));
        }
    }
    Ok(())
}

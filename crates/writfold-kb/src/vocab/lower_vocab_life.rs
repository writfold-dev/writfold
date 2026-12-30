//! Lifecycle lowering for `.vocab` CST declarations (#1815).
use super::decl_invariants::{Form, Invariant};
use super::lower_vocab::line_of;
use super::{Decl, Lifecycle, Need};
use crate::defs::{Sink, Spanned};
use writfold_records::vocab::ast::{LifeItem, LifecycleDecl, NameTok};
use writfold_sources::diag::Report;

pub(super) fn lower_lifecycle(
    l: &LifecycleDecl,
    shown: &str,
    text: &str,
) -> Result<Lifecycle, Report> {
    let mut life = Lifecycle {
        name: l.name.value.clone(),
        states: Vec::new(),
        states_at: Vec::new(),
        edges: Vec::new(),
        edges_at: Vec::new(),
        past: Vec::new(),
        past_at: Vec::new(),
        finals: Vec::new(),
        finals_at: Vec::new(),
        needs: Vec::new(),
        invariants: Vec::new(),
        at: Decl {
            path: shown.to_owned(),
            line: line_of(text, l.name.span.start),
        },
    };
    if let Some(s) = &l.starts {
        add_state(&mut life, s);
    }
    for item in &l.items {
        lower_life_item(&mut life, item);
    }
    for ((from, to), span) in life
        .edges
        .iter()
        .zip(life.edges_at.iter())
        .chain(life.past.iter().zip(life.past_at.iter()))
    {
        if life.finals.contains(from) {
            let mut sink = Sink::new(shown, text);
            sink.error(
                "value.conflict",
                Some(*span),
                format!("edge `{from} -> {to}` leaves final state `{from}`"),
            )
            .label("final state cannot have outgoing changes");
            return Err(sink.report());
        }
    }
    Ok(life)
}

fn add_state(life: &mut Lifecycle, tok: &NameTok) {
    if !life.states.contains(&tok.value) {
        life.states.push(tok.value.clone());
        life.states_at.push(tok.span);
    }
}

fn lower_life_item(life: &mut Lifecycle, item: &LifeItem) {
    match item {
        LifeItem::Change {
            from,
            to,
            after_the_fact,
            needs_gates,
            span,
        } => {
            add_state(life, from);
            add_state(life, to);
            if *after_the_fact {
                life.past.push((from.value.clone(), to.value.clone()));
                life.past_at.push(*span);
            } else {
                life.edges.push((from.value.clone(), to.value.clone()));
                life.edges_at.push(*span);
            }
            if !needs_gates.is_empty() {
                life.needs.push(Need {
                    edge: (from.value.clone(), to.value.clone()),
                    key: Spanned {
                        value: format!("{} -> {}", from.value, to.value),
                        span: *span,
                    },
                    gates: needs_gates
                        .iter()
                        .map(|g| format!("gate:{}", g.value))
                        .collect(),
                });
            }
        }
        LifeItem::State(ns, _) => {
            for n in ns {
                add_state(life, n);
            }
        }
        LifeItem::Final(ns, _) => {
            for n in ns {
                add_state(life, n);
                if !life.finals.contains(&n.value) {
                    life.finals.push(n.value.clone());
                    life.finals_at.push(n.span);
                }
            }
        }
        LifeItem::Never { from, to, span } => {
            life.invariants.push(Invariant {
                form: Form::Never(from.value.clone(), to.value.clone()),
                span: *span,
            });
        }
        LifeItem::Through {
            via,
            from,
            to,
            span,
        } => {
            life.invariants.push(Invariant {
                form: Form::Through(from.value.clone(), to.value.clone(), via.value.clone()),
                span: *span,
            });
        }
        LifeItem::AllReachFinal(span) => {
            life.invariants.push(Invariant {
                form: Form::ReachesFinal(None),
                span: *span,
            });
        }
        LifeItem::ReachFinalFrom(ns, _) => {
            for n in ns {
                life.invariants.push(Invariant {
                    form: Form::ReachesFinal(Some(n.value.clone())),
                    span: n.span,
                });
            }
        }
    }
}

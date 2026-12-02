//! The passes over a whole vocabulary (#291), after each file parsed: the
//! names a file uses are declared ([`check`], here), a kind's parents and
//! fields agree ([`super::sema_kind`]) and a lifecycle's states and
//! `[needs]` make sense ([`super::sema_life`]). Run by `kb lint` and
//! `kb vocab check`. Every fault is a diagnostic at the place it was
//! written, with what was written and the one change that fixes it. No
//! pass changes what a record read or a write decides; that stays with
//! the kernels. Tested, with a golden diagnostic per message.
//!
//! Names are looked up in [`Names`], never compared as raw strings: a
//! reference is qualified (`infra/service`) or short, and a short one
//! resolves in the namespace of the file that wrote it, then the root
//! (#298, [`super::names`]).
use super::names::{self, Found};
use super::{Kind, Lifecycle, Relation};
use crate::defs::Sink;
use writfold_core::diag::suggest::did_you_mean;
use writfold_core::diag::{Report, Severity, Span};

/// One parsed file with the text it was read from.
pub struct Ent<'a, T> {
    /// The declared name with its namespace: `infra/service`.
    pub qname: String,
    pub shown: &'a str,
    pub text: &'a str,
    pub decl: &'a T,
}

impl<T> Ent<'_, T> {
    /// The namespace of the file: empty for the root.
    pub fn ns(&self) -> &str {
        names::split(&self.qname).0
    }
}

/// The qualified names the vocabulary directories define: one per file,
/// whether or not the file parsed (a name whose file has errors is not
/// undefined).
#[derive(Default)]
pub struct Names {
    pub kinds: Vec<String>,
    pub lifecycles: Vec<String>,
}

impl Names {
    /// What `name`, written in namespace `from`, finds.
    pub fn kind(&self, from: &str, name: &str) -> Found {
        names::find(self.kinds.iter().map(String::as_str), from, name)
    }

    pub fn lifecycle(&self, from: &str, name: &str) -> Found {
        names::find(self.lifecycles.iter().map(String::as_str), from, name)
    }

    pub fn kind_choices(&self) -> Vec<&str> {
        self.kinds.iter().map(String::as_str).collect()
    }

    pub fn lifecycle_choices(&self) -> Vec<&str> {
        self.lifecycles.iter().map(String::as_str).collect()
    }
}

/// Every declaration that parsed.
#[derive(Default)]
pub struct Input<'a> {
    pub kinds: Vec<Ent<'a, Kind>>,
    pub relations: Vec<Ent<'a, Relation>>,
    pub lifecycles: Vec<Ent<'a, Lifecycle>>,
    pub names: Names,
}

impl<'a> Input<'a> {
    /// The kind `name` names when written in namespace `from`.
    pub fn kind(&self, from: &str, name: &str) -> Option<&Ent<'a, Kind>> {
        let known = self.kinds.iter().map(|k| k.qname.as_str());
        match names::find(known, from, name) {
            Found::One(at) => self.kinds.get(at),
            _ => None,
        }
    }
}

/// `file.toml line N`, where a declaration of another file is.
pub(super) fn whence<T>(e: &Ent<'_, T>, span: Span) -> String {
    let at = Sink::new(e.shown, e.text).at(span);
    format!("{} line {}", e.shown, at.line)
}

/// A name that finds no file: `ref.undefined`, offering the qualified
/// names near it.
pub(super) fn undefined(
    s: &mut Sink<'_>,
    span: Option<Span>,
    (what, name, dir): (&str, &str, &str),
    (from, known): (&str, &[&str]),
) {
    let why = format!("{what} {name:?} is not defined");
    let d = s.push(Severity::Error, "ref.undefined", span, why);
    let (home, short) = (from, !name.contains('/'));
    d.label = match (home.is_empty(), short) {
        (false, true) => format!("no {dir}/{home}/{name}.toml, and none in the root"),
        _ => format!("no {dir}/{name}.toml"),
    };
    d.help = did_you_mean(&names::near(name, known), '`');
    if d.help.is_none() {
        d.help = Some(format!("add {dir}/{name}.toml, or name one that exists"));
    }
}

/// A short name that two declarations answer at the step that decided.
/// `ref.ambiguous`: nothing is chosen, and every candidate is listed.
pub(super) fn ambiguous(
    s: &mut Sink<'_>,
    span: Option<Span>,
    (what, name): (&str, &str),
    candidates: &[&str],
) {
    let all = candidates.join(" or ");
    let why = format!("{what} {name:?} is ambiguous: {all}");
    let d = s.push(Severity::Error, "ref.ambiguous", span, why);
    d.label = "more than one declaration".into();
    d.help = Some(format!("write the qualified name: {all}"));
}

/// Look a name up, and report it when it finds none or several. `true`
/// when it found one.
pub(super) fn resolve(
    s: &mut Sink<'_>,
    span: Option<Span>,
    (what, name, dir): (&str, &str, &str),
    (from, known): (&str, &[&str]),
) -> bool {
    match names::find(known.iter().copied(), from, name) {
        Found::One(_) => true,
        Found::Missing => {
            undefined(s, span, (what, name, dir), (from, known));
            false
        }
        Found::Many(at) => {
            let listed: Vec<&str> = at.iter().filter_map(|i| known.get(*i).copied()).collect();
            ambiguous(s, span, (what, name), &listed);
            false
        }
    }
}

fn lifecycle_ref(
    s: &mut Sink<'_>,
    (name, span): (&Option<String>, Option<Span>),
    (from, input): (&str, &Input),
) {
    let Some(name) = name else { return };
    let dir = super::LIFECYCLES;
    let known = input.names.lifecycle_choices();
    resolve(s, span, ("lifecycle", name, dir), (from, &known));
}

fn relation(s: &mut Sink<'_>, e: &Ent<'_, Relation>, input: &Input) {
    let r = e.decl;
    lifecycle_ref(s, (&r.lifecycle, r.lifecycle_at), (e.ns(), input));
    if let (Some(each), None) = (&r.each_from, &r.from) {
        // No `from` means every asset of every kind is judged (#321).
        let why = format!(
            "relation {:?} has `each_from` and no `from`, so every asset of every kind is judged",
            e.qname
        );
        let d = s.push(Severity::Warning, "value.conflict", Some(each.span), why);
        d.label = "counted over every asset".into();
        d.help = Some("add `from = [...]` naming the kinds that must have it".into());
    }
    for end in [&r.from, &r.to].into_iter().flatten() {
        for (word, span) in end.words.iter().zip(&end.spans) {
            let known = input.names.kind_choices();
            let at = (e.ns(), known.as_slice());
            resolve(s, Some(*span), ("kind", word, super::KINDS), at);
        }
    }
}

/// Every fault among the declarations of `input`.
pub fn check(input: &Input<'_>) -> Report {
    let mut report = Report::default();
    let mut add = |s: Sink<'_>| {
        if !s.found.is_empty() {
            report.extend(s.report());
        }
    };
    for e in &input.kinds {
        let mut s = Sink::new(e.shown, e.text);
        let life = (&e.decl.lifecycle, e.decl.lifecycle_at);
        lifecycle_ref(&mut s, life, (e.ns(), input));
        super::sema_kind::kind(&mut s, e, input);
        add(s);
    }
    for e in &input.relations {
        let mut s = Sink::new(e.shown, e.text);
        relation(&mut s, e, input);
        add(s);
    }
    for e in &input.lifecycles {
        let mut s = Sink::new(e.shown, e.text);
        super::sema_life::lifecycle(&mut s, e.decl);
        add(s);
    }
    report
}

fn ents<'a, T>(group: &'a super::Group<T>) -> Vec<Ent<'a, T>> {
    let read = |f: &'a super::Parsed<T>| {
        let decl = f.value.as_ref().ok()?;
        Some(Ent {
            qname: f.qname(),
            shown: f.shown.as_str(),
            text: f.text.as_str(),
            decl,
        })
    };
    group.files.iter().filter_map(read).collect()
}

/// Every fault among the declarations of a loaded vocabulary (`kb vocab
/// check`); the faults of files that did not parse are the readers'.
pub fn of_vocabulary(v: &super::Vocabulary) -> Report {
    let qnames = |files: Vec<String>| files;
    let input = Input {
        kinds: ents(&v.kinds),
        relations: ents(&v.relations),
        lifecycles: ents(&v.lifecycles),
        names: Names {
            kinds: qnames(v.kinds.files.iter().map(super::Parsed::qname).collect()),
            lifecycles: qnames(
                v.lifecycles
                    .files
                    .iter()
                    .map(super::Parsed::qname)
                    .collect(),
            ),
        },
    };
    check(&input)
}

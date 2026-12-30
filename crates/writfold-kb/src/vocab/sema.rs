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
use writfold_core::guard::Fact;
use writfold_sources::diag::suggest::did_you_mean;
use writfold_sources::diag::{Report, Severity, Span};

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
    /// The namespaces of each that could not be listed.
    pub unlisted_kinds: Vec<String>,
    pub unlisted_lifecycles: Vec<String>,
}

impl Names {
    /// What `name`, written in namespace `from`, finds.
    pub fn kind(&self, from: &str, name: &str) -> Found {
        let known = self.kinds.iter().map(String::as_str);
        names::find(known, &self.unlisted_kinds, (from, name))
    }

    pub fn lifecycle(&self, from: &str, name: &str) -> Found {
        let known = self.lifecycles.iter().map(String::as_str);
        names::find(known, &self.unlisted_lifecycles, (from, name))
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
        match names::find(known, &self.names.unlisted_kinds, (from, name)) {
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

/// `each_from` with no `from` (a warning; the relation's names are the
/// checker's, [`super::wf_render::relation`]).
fn relation(s: &mut Sink<'_>, e: &Ent<'_, Relation>) {
    let r = e.decl;
    if let (Some(each), None) = (&r.each_from, r.left()) {
        // No `from` means every asset of every kind is judged (#321).
        let why = format!(
            "relation {:?} has `each_from` and no `from`, so every asset of every kind is judged",
            e.qname
        );
        let d = s.push(Severity::Warning, "value.conflict", Some(each.span), why);
        d.label = "counted over every asset".into();
        d.help = Some("add `from = [...]` naming the kinds that must have it".into());
    }
}

/// Every fault among the declarations of `input`: the clauses of `WF`
/// decided by the proved checker (`writfold_core::ontology::check`,
/// [`super::wf`]) and said by [`super::wf_render`], then the warnings
/// and the checks `WF` does not state, pass by pass.
pub fn check(input: &Input<'_>) -> Report {
    check_with(input, (true, true, true))
}

fn check_with(input: &Input<'_>, whole: (bool, bool, bool)) -> Report {
    let normal = super::wf::normal(input, whole);
    let faults = super::wf::faults(&normal);
    let cx = super::wf_render::Cx {
        n: &normal,
        faults: &faults,
        input,
    };
    let mut report = Report::default();
    let mut add = |s: Sink<'_>| {
        if !s.found.is_empty() {
            report.extend(s.report());
        }
    };
    for (at, e) in input.kinds.iter().enumerate() {
        let mut s = Sink::new(e.shown, e.text);
        super::wf_render::kind(&mut s, &cx, at, e);
        super::sema_kind::kind(&mut s, e, &cx);
        add(s);
    }
    for (at, e) in input.relations.iter().enumerate() {
        let mut s = Sink::new(e.shown, e.text);
        super::wf_render::relation(&mut s, &cx, at, e);
        relation(&mut s, e);
        add(s);
    }
    for (at, e) in input.lifecycles.iter().enumerate() {
        let mut s = Sink::new(e.shown, e.text);
        super::wf_render::lifecycle(&mut s, &cx, at, e);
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

/// The declarations of a loaded vocabulary that parsed, and every file's name.
fn qnames<T>(files: &[super::Parsed<T>]) -> Vec<String> {
    files.iter().map(super::Parsed::qname).collect()
}

fn input_of(v: &super::Vocabulary) -> Input<'_> {
    Input {
        kinds: ents(&v.kinds),
        relations: ents(&v.relations),
        lifecycles: ents(&v.lifecycles),
        names: Names {
            kinds: qnames(&v.kinds.files),
            lifecycles: qnames(&v.lifecycles.files),
            unlisted_kinds: v.kinds.unlisted_namespaces.clone(),
            unlisted_lifecycles: v.lifecycles.unlisted_namespaces.clone(),
        },
    }
}

/// Every fault among the declarations of a loaded vocabulary (`kb vocab
/// check`); the faults of files that did not parse are the readers'.
pub fn of_vocabulary(v: &super::Vocabulary) -> Report {
    let mut report = check_with(&input_of(v), whole_dirs(v));
    // While a directory cannot be listed, a name it may declare is not
    // known to be undefined (#1659).
    let unlisted = [
        (v.kinds.unlisted.is_some(), "kind "),
        (v.lifecycles.unlisted.is_some(), "lifecycle "),
    ];
    report.diagnostics.retain(|d| {
        d.code != "ref.undefined"
            || (unlisted.iter()).all(|(hidden, what)| !hidden || !d.message.starts_with(what))
    });
    report.extend(super::rule_check::check_all(v));
    report
}

/// What the proved checker (`writfold_core::ontology::check`) finds in
/// the declarations of a loaded vocabulary that parsed, each fault once.
pub fn faults(v: &super::Vocabulary) -> Vec<writfold_core::ontology::Fault> {
    super::wf::faults(&super::wf::normal(&input_of(v), whole_dirs(v)))
}

fn whole_dirs(v: &super::Vocabulary) -> (bool, bool, bool) {
    (v.kinds.whole(), v.relations.whole(), v.lifecycles.whole())
}

fn whole(v: &super::Vocabulary) -> bool {
    let (k, r, l) = whole_dirs(v);
    k && r && l
}

/// The proved verdict on a loaded vocabulary
/// (`writfold_core::ontology::well_formed`): no when the checker found a
/// fault; yes only when every file of the three directories read and it
/// found none; otherwise unknown. A vocabulary that did not read is never
/// a well-formed empty one.
pub fn well_formed(v: &super::Vocabulary) -> Fact {
    let input = input_of(v);
    let has_fault = !super::wf::faults(&super::wf::normal(&input, whole_dirs(v))).is_empty()
        || super::sema_graph::has_extra_fault(&input);
    writfold_core::ontology::well_formed(whole(v), has_fault)
}

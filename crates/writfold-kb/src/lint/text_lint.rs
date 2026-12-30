//! `kb lint` over references in instruction text (RFC
//! 2026-12-19-instruction-references): `text.ref-undefined` for an id form
//! that names nothing defined, `text.path-missing` for a path that does
//! not exist or leaves its root. Both are warnings; the text is advice.
//! An id resolves as `ref.undefined` resolves it, in both roots, through
//! `account::search`: when a definition file of that kind did not parse,
//! the reference is not reported. A KB-root text that names something a
//! repository could define is not reported when no repository is in view.
use super::File;
use super::graph::{Graph, NodeKind};
use crate::agents::text_refs::{Source, node_kind, sources, within};
use crate::defs::Sink;
use crate::defs::md_refs::Form;
use writfold_core::account::search;
use writfold_core::guard::Fact;
use writfold_sources::diag::suggest::{did_you_mean, suggest};
use writfold_sources::diag::{Report, Severity, Span};

/// How many texts and references were read, and the warnings, each with
/// the definition file that owns the text.
pub struct Found {
    pub texts: usize,
    pub refs: usize,
    pub reports: Vec<(String, Report)>,
}

impl Found {
    /// Nothing read.
    pub fn none() -> Found {
        Found {
            texts: 0,
            refs: 0,
            reports: Vec::new(),
        }
    }
}

fn span_of(s: &Source, at: (usize, usize)) -> Option<Span> {
    match s.inline {
        Some(key) => Some(key),
        None => Some(Span::new(at.0, at.1)),
    }
}

fn line_in(s: &Source, at: usize) -> usize {
    s.text.get(..at).map_or(1, |t| t.matches('\n').count() + 1)
}

fn undefined(
    g: &Graph,
    s: &Source,
    repo: bool,
    found: &crate::defs::md_refs::Found,
) -> Option<Report> {
    let kind = node_kind(found.form)?;
    let covered = s.origin == crate::gate::def::Origin::Kb && !repo && kind != NodeKind::Mode;
    let defined = g.find(kind, &found.target).is_some();
    match search(g.whole_of(kind), defined) {
        Fact::Unmet if !covered => {}
        _ => return None,
    }
    let mut sink = Sink::new(&s.shown, &s.text);
    let noun = match kind {
        NodeKind::Mode => "delivery mode",
        other => other.word(),
    };
    let why = format!("no {noun} {} is defined", found.target);
    let span = span_of(s, (found.start, found.end));
    let d = sink.push(Severity::Warning, "text.ref-undefined", span, why);
    let word = found.form.word();
    let text = format!("`{word}:{}`", found.target);
    d.notes.push(named(s, &text, found));
    let known: Vec<&str> = (g.nodes.iter())
        .filter(|n| n.kind == kind)
        .map(|n| n.id.as_str())
        .collect();
    d.help = did_you_mean(&suggest(&found.target, &known), '`');
    Some(sink.report())
}

fn named(s: &Source, text: &str, found: &crate::defs::md_refs::Found) -> String {
    let at = match s.inline {
        Some(_) => format!(" (line {} of the text)", line_in(s, found.start)),
        None => String::new(),
    };
    format!(
        "named as {text} in the instructions of {} {} ({}){at}",
        s.kind.word(),
        s.id,
        s.owner
    )
}

fn path_missing(s: &Source, found: &crate::defs::md_refs::Found) -> Option<Report> {
    let base = match found.form {
        Form::Path => std::path::PathBuf::new(),
        Form::Link => s.dir.clone(),
        _ => return None,
    };
    let why = match within(&base, &found.target) {
        None => format!("{} leaves the root", found.target),
        Some(rel) if s.root.join(&rel).exists() => return None,
        Some(_) => format!("{} does not exist", found.target),
    };
    let mut sink = Sink::new(&s.shown, &s.text);
    let span = span_of(s, (found.start, found.end));
    let d = sink.push(Severity::Warning, "text.path-missing", span, why);
    let text = match found.form {
        Form::Path => format!("`path:{}`", found.target),
        _ => format!("a link to {}", found.target),
    };
    d.notes.push(named(s, &text, found));
    Some(sink.report())
}

/// Every warning among the texts of `all`, over the graph's reading.
pub fn check(all: &[File], g: &Graph, repo: bool) -> Found {
    let texts = sources(all);
    let mut out = Found {
        texts: texts.len(),
        refs: 0,
        reports: Vec::new(),
    };
    for s in &texts {
        for found in &s.refs {
            out.refs += 1;
            let warned = undefined(g, s, repo, found).or_else(|| path_missing(s, found));
            if let Some(r) = warned {
                out.reports.push((s.owner.clone(), r));
            }
        }
    }
    out
}

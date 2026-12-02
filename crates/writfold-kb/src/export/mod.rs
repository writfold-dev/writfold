//! `writfold kb export --shapes|--graph|--manifest [--base IRI]` (#330,
//! RFC 2026-12-02-vocabulary-standards-profile, "The projection"): the
//! vocabulary as RDFS classes and SHACL Core shapes, the asset and
//! relationship records as a data graph, and a manifest of what was
//! carried, what the profile sets out and what is left over. Derived and
//! never read back; native TOML stays the only source. The graphs are
//! sorted N-Triples written by hand, the last line the usual trailer as a
//! `#` comment with `export=whole|partial carried=N set_out=N left=N`.
//! Whether it is whole is law U's proved `account::whole` over the
//! entries ([`profile`]); everything else is rendering, tested. The
//! account is of the pair: each part prints the same trailer.
pub mod graph;
mod graph_rel;
pub mod names;
pub mod nt;
pub mod profile;
pub mod shapes;
mod shapes_rel;

use crate::emit::{Answer, Frame, Output};
use crate::error::Result;
use crate::session::Session;
use crate::vocab::Vocabulary;
use nt::Graph;
use profile::{Entry, Tally};
use serde_json::json;

/// What `kb export` prints.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Part {
    /// The vocabulary: RDFS classes and SHACL Core shapes.
    Shapes,
    /// The asset and relationship records.
    Graph,
    /// What was carried, set out and left over, as JSON.
    Manifest,
}

impl Part {
    pub fn word(self) -> &'static str {
        match self {
            Part::Shapes => "shapes",
            Part::Graph => "graph",
            Part::Manifest => "manifest",
        }
    }
}

/// The export: both graphs built, every entry accounted, one part
/// printed before the trailer.
pub fn execute(session: &Session<'_>, budget: usize, (part, base): (Part, &str)) -> Result<Output> {
    let n = names::Names::new(base);
    let (mut shapes, mut data, mut entries) = (Graph::default(), Graph::default(), Vec::new());
    let v = session.vocabulary();
    let kept = match v {
        Some(v) => shapes::project(v, (&n, &mut shapes), &mut entries),
        None => {
            let none = Entry::new("vocabulary", "kind", "").left("no vocabulary is declared");
            entries.push(none);
            shapes::Kept::default()
        }
    };
    graph::project(session, (v, &kept), (&n, &mut data), &mut entries)?;
    entries.extend(profile::standing());
    let tally = profile::tally(&profile::PROFILE, &mut entries);
    let answer = answer(v, base, &tally);
    let frame = Frame {
        verb: "export".into(),
        args: vec![part.word().into(), format!("base={base}")],
        budget,
        cursor: None,
        json: part == Part::Manifest,
    };
    let mut output = session.emit(&answer, &frame)?;
    let body = match part {
        Part::Shapes => shapes.text(),
        Part::Graph => data.text(),
        Part::Manifest => String::new(),
    };
    output.text = body + &output.text;
    Ok(output)
}

/// One line of a note: a line break in a name would end the comment.
fn line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

fn answer(v: Option<&Vocabulary>, base: &str, t: &Tally) -> Answer {
    let mut answer = Answer::default();
    let said = if t.whole { "whole" } else { "partial" };
    answer.words.push(("export", said.to_owned()));
    for (name, list) in [
        ("carried", &t.carried),
        ("set_out", &t.set_out),
        ("left", &t.left),
    ] {
        answer.words.push((name, list.len().to_string()));
        answer.trailer_json.push((name, json!(list.len())));
    }
    let identity = v.map(Vocabulary::identity);
    if let Some(id) = &identity {
        answer
            .words
            .push(("identity", crate::vocab::check::short(id)));
    }
    answer.flagged = !t.whole;
    for item in &t.left {
        let word = |k: &str| item[k].as_str().unwrap_or_default().to_owned();
        let shown = format!(
            "left over: {} {}: {}",
            word("entity"),
            word("construct"),
            word("why")
        );
        answer.notes.push(line(&shown));
    }
    let document = json!({
        "schema": profile::SCHEMA, "profile": profile::NAME, "base": base,
        "identity": identity, "export": said,
        "carried": t.carried, "set_out": t.set_out, "left": t.left,
    });
    answer.document = Some(("export", document));
    answer
}

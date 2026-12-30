//! `kb lint --records` of `kind=vocab` citations (#307): a token whose
//! `id` is not a reference, whose `def` is not a digest, or whose
//! reference never resolved (an undeclared name with its nearest
//! declaration, an ambiguous name, a part its declaration lacks). Lint
//! reports what never resolved; `kb stale` reports what resolved once and
//! has since changed. A directory with a file that did not read is not
//! said to lack a name (`vocab check` reports the file). Tested IO.
use super::Sink;
use crate::model::Citation;
use crate::stale::vocab_cite::is_def;
use crate::vocab::cited::{Located, Lookup};
use crate::vocab::vref::{self, VRef};
use writfold_sources::diag::Span;
use writfold_sources::diag::suggest::did_you_mean;

/// The span of `key=value` inside a token that starts at `token`.
fn value_span(token: Span, raw: &str, key: &str, value: &str) -> Span {
    let start = raw
        .find(&format!(" {key}={value}"))
        .map(|at| at + key.len() + 2);
    let from = usize::try_from(token.start).unwrap_or(0);
    match start {
        Some(at) => Span::new(from + at, from + at + value.len()),
        None => token,
    }
}

fn field(c: &Citation, key: &str) -> Option<String> {
    let map: serde_json::Value = serde_json::from_str(&c.fields).ok()?;
    map.get(key)?.as_str().map(str::to_owned)
}

/// The faults of one `kind=vocab` token, at `token` (its span).
pub fn check(sink: &mut Sink<'_>, token: Span, c: &Citation, lookup: &Lookup<'_>) {
    let id = field(c, "id");
    let r = id.as_deref().and_then(vref::parse);
    let Some(r) = r else {
        let at = id
            .as_deref()
            .map_or(token, |id| value_span(token, &c.raw, "id", id));
        let d = sink.error(
            "value.form",
            Some(at),
            "`id` is not a vocabulary reference".into(),
        );
        d.label("not a reference");
        d.help(format!("write id={}", vref::FORM));
        return;
    };
    let def = field(c, "def");
    if !def.as_deref().is_some_and(is_def) {
        let at = def
            .as_deref()
            .map_or(token, |def| value_span(token, &c.raw, "def", def));
        let why = "`def` is not 16 hexadecimal digits".to_owned();
        let d = sink.error("value.form", Some(at), why);
        d.label("not a digest");
        d.help(
            "replace the token with the one `writfold kb cite make --kind vocab id=...` prints"
                .into(),
        );
        return;
    }
    let at = value_span(token, &c.raw, "id", id.as_deref().unwrap_or_default());
    match lookup.locate(&r, None) {
        Located::Many(names) => ambiguous(sink, at, &r, &names),
        Located::Missing(g) if g.has.is_some() => part(sink, at, &r, &g.has.unwrap_or_default()),
        Located::Missing(g) if g.whole => undeclared(sink, at, &r, &g.near),
        _ => {}
    }
}

fn undeclared(sink: &mut Sink<'_>, at: Span, r: &VRef, near: &[String]) {
    let word = r.sort.word();
    let why = format!("{word} {:?} is not declared", r.name);
    let d = sink.error("ref.undefined", Some(at), why);
    d.label(&format!("no {}/{}.toml", r.sort.dir(), r.name));
    let candidates: Vec<String> = near.iter().map(|n| format!("{word}:{n}")).collect();
    let candidates: Vec<&str> = candidates.iter().map(String::as_str).collect();
    d.help = did_you_mean(&candidates, '`');
}

fn ambiguous(sink: &mut Sink<'_>, at: Span, r: &VRef, names: &[String]) {
    let why = format!(
        "{} {:?} names {} declarations",
        r.sort.word(),
        r.name,
        names.len()
    );
    let d = sink.error("ref.ambiguous", Some(at), why);
    d.label("which one?");
    d.help(format!("write one of {}", names.join(", ")));
}

fn part(sink: &mut Sink<'_>, at: Span, r: &VRef, has: &[String]) {
    let (what, plural, named) = r.part_words();
    let why = format!("{} {} has no {what} {named:?}", r.sort.word(), r.name);
    let d = sink.error("ref.undefined", Some(at), why);
    let article = if what == "edge" { "an" } else { "a" };
    d.label(&format!("not {article} {what} of {}", r.name));
    d.note(match has.is_empty() {
        true => format!("it has no {plural}"),
        false => format!("its {plural} are {}", has.join(", ")),
    });
}

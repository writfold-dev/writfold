//! `export --shapes|--graph|--manifest [--base IRI]` (#330): parsing only.
use super::args::Common;
use writfold_kb::Verb;
use writfold_kb::export::Part;
use writfold_kb::export::nt::{DEFAULT_BASE, valid_base};

/// The switches that choose the part; `--manifest` is a value on `impact`.
pub const SWITCHES: [&str; 3] = ["shapes", "graph", "manifest"];
/// The flags `export` accepts.
pub const FLAGS: &[&str] = &["shapes", "graph", "manifest", "base"];

const USAGE: &str = "usage: export --shapes|--graph|--manifest [--base IRI]";

/// The typed verb, or why the line does not name one.
pub fn verb(common: &Common, positional: &[String]) -> Result<Verb, String> {
    if !positional.is_empty() {
        return Err(USAGE.into());
    }
    let chosen: Vec<Part> = [Part::Shapes, Part::Graph, Part::Manifest]
        .into_iter()
        .filter(|p| common.switches.iter().any(|s| s == p.word()))
        .collect();
    let [part] = chosen.as_slice() else {
        return Err(format!("{USAGE} (exactly one of the three)"));
    };
    if common.json && *part != Part::Manifest {
        return Err("export --shapes and --graph print N-Triples; --manifest is the JSON".into());
    }
    let base = super::writes::get(common, "base").unwrap_or_else(|| DEFAULT_BASE.to_owned());
    if !valid_base(&base) {
        return Err(format!(
            "--base {base:?} is not an absolute IRI prefix (a scheme, `:`, and no space or <>\"{{}}|^`\\)"
        ));
    }
    Ok(Verb::Export { part: *part, base })
}

//! The graph verbs' arguments: `impact`, `path` and `--rel` (#312).
use super::args::Common;
use writfold_kb::Verb;
use writfold_kb::verbs::impact::Direction;

pub fn impact(common: &Common, target: String) -> Result<Verb, String> {
    let direction = match common.direction.as_deref() {
        None => Direction::Both,
        Some(text) => Direction::parse(text)
            .ok_or_else(|| format!("--direction must be in, out or both, not {text}"))?,
    };
    let inferred = match common.include.as_deref() {
        None => false,
        Some("inferred") => true,
        Some(other) => return Err(format!("--include takes only inferred, not {other}")),
    };
    narrowed(
        common,
        Verb::Impact {
            target,
            depth: common.depth.unwrap_or(2),
            direction,
            inferred,
            manifest: super::writes::get(common, "manifest").map(std::path::PathBuf::from),
        },
    )
}

/// `--rel R[,R]`: the relations a walk follows (#312).
fn rels(common: &Common) -> Result<Vec<String>, String> {
    let list = super::writes::items(common, "rel");
    match (common.values.contains_key("rel"), list.is_empty()) {
        (true, true) => Err("--rel takes relation names, as in --rel depends-on,owned-by".into()),
        _ => Ok(list),
    }
}

/// The verb, restricted to the relations `--rel` names, if it has any.
pub fn narrowed(common: &Common, verb: Verb) -> Result<Verb, String> {
    let rels = rels(common)?;
    Ok(match rels.is_empty() {
        true => verb,
        false => Verb::Narrowed {
            rels,
            verb: Box::new(verb),
        },
    })
}

/// `path A B [--rel R,…] [--direction in|out|both] [--depth N]` (#312).
pub fn path(common: &Common, positional: &[String]) -> Result<Verb, String> {
    let direction = match common.direction.as_deref() {
        None => Direction::Out,
        Some(text) => Direction::parse(text)
            .ok_or_else(|| format!("--direction must be in, out or both, not {text}"))?,
    };
    match positional {
        [from, to] => Ok(Verb::Path {
            from: from.clone(),
            to: to.clone(),
            rels: rels(common)?,
            direction,
            depth: common.depth.unwrap_or(6),
        }),
        _ => Err("path takes exactly two records: path A B".into()),
    }
}

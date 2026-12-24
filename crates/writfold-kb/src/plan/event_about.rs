//! The `gates` list of a done event: which subject a step was advanced
//! about (#1215), and the gate's other subjects that were not met then.
use super::event::{Parsed, text};
use serde_json::{Value, json};

/// What a gate was about when a step was advanced with `--about` (#1215),
/// and the gate's other subjects that were not met then.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct AboutMet {
    pub gate: String,
    /// The named subject's text values.
    pub about: crate::gate::about::Values,
    pub met_by: Option<String>,
    /// Each other subject not met, with its standing.
    pub not_met: Vec<(crate::gate::about::Values, String)>,
}

pub(super) fn json(a: &AboutMet) -> Value {
    let to_json = crate::gate::about::to_json;
    let not_met: Vec<Value> = (a.not_met.iter())
        .map(|(about, standing)| json!({"about": to_json(about), "standing": standing}))
        .collect();
    json!({"gate": a.gate, "about": to_json(&a.about), "met_by": a.met_by, "not_met": not_met})
}

fn about_values(v: &Value) -> Parsed<crate::gate::about::Values> {
    crate::gate::about::parse(v)?.ok_or_else(|| "about is missing".into())
}

fn about_met(v: &Value) -> Parsed<AboutMet> {
    let not_met = |n: &Value| Ok((about_values(n)?, text(n, "standing")?));
    Ok(AboutMet {
        gate: text(v, "gate")?,
        about: about_values(v)?,
        met_by: match v.get("met_by") {
            Some(Value::Null) | None => None,
            Some(_) => Some(text(v, "met_by")?),
        },
        not_met: match v.get("not_met") {
            Some(Value::Array(items)) => items.iter().map(not_met).collect::<Parsed<_>>()?,
            _ => return Err("not_met is not a list".into()),
        },
    })
}

pub(super) fn parse(v: &Value) -> Parsed<Vec<AboutMet>> {
    match v.get("gates") {
        None => Ok(Vec::new()),
        Some(Value::Array(items)) if !items.is_empty() => items.iter().map(about_met).collect(),
        Some(_) => Err("gates is not a non-empty list".into()),
    }
}

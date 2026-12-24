//! `plan compare LOOP --gate G --round N --run ID --at COMMIT`: arguments only.
use super::super::args::Common;
use super::super::writes::get;
use super::USAGE;
use writfold_kb::Verb;
use writfold_kb::plan::PlanVerb;

pub(super) fn verb(common: &Common, args: &[String]) -> Result<Verb, String> {
    use writfold_kb::plan::comparison::Query;
    let [_, parent] = args else {
        return Err(USAGE.into());
    };
    if !common.steps.is_empty()
        || !common.switches.is_empty()
        || common
            .values
            .keys()
            .any(|k| !matches!(k.as_str(), "run" | "gate" | "round"))
    {
        return Err(USAGE.into());
    }
    if common.at.as_deref().is_none_or(str::is_empty) {
        return Err("plan compare needs --at COMMIT".into());
    }
    let need = |name: &str| {
        get(common, name)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("plan compare needs --{name}"))
    };
    let round = need("round")?
        .parse::<u64>()
        .ok()
        .filter(|n| *n >= 2)
        .ok_or("--round must be an integer of at least 2")?;
    let query = Query {
        parent: parent.clone(),
        gate: need("gate")?,
        run: need("run")?,
        round,
    };
    query.validate().map_err(str::to_owned)?;
    Ok(Verb::Plan(PlanVerb::Compare(query)))
}

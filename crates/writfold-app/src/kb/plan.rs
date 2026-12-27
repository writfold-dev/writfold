//! `writfold kb plan`: arguments only; the run graph is in `writfold_kb::plan`.
mod revise;
use super::args::Common;
use super::writes::get;
use std::path::PathBuf;
use writfold_kb::Verb;
use writfold_kb::plan::{PlanVerb, Selection};

pub const USAGE: &str = "usage: plan set <template>|--from FILE|- [--run ID] [--repo DIR] | plan use <template> [--again] [--run ID] [--repo DIR] | plan status [--run ID] [--repo DIR] [--gates] | plan revise --run ID --parent HASH --step PATH … --reason TEXT --by WHO [--repo DIR] | plan compare LOOP --gate G --round N --run ID --at COMMIT | plan again [--run ID] [--repo DIR] | plan advance [--run ID] [--repo DIR] | plan skip --reason TEXT --by WHO [--run ID] [--repo DIR] | plan repin --reason TEXT --by WHO [--step PATH --premise ID --revision REV] [--run ID] [--repo DIR]";

/// The plan verb, or why the arguments do not name one.
pub fn verb(common: &Common, positional: &[String]) -> Result<Verb, String> {
    let run = get(common, "run");
    let repo = get(common, "repo").map(PathBuf::from);
    let from = get(common, "from").map(PathBuf::from);
    let (reason, by) = (get(common, "reason"), get(common, "by"));
    let sub = positional.first().map(String::as_str);
    if sub == Some("revise") {
        return revise::verb(common, positional);
    }
    if common.values.contains_key("parent") {
        return Err("--parent belongs to plan revise".into());
    }
    if sub == Some("compare") {
        return comparison(common, positional);
    }
    if get(common, "gate").is_some() || get(common, "round").is_some() {
        return Err("--gate and --round belong to plan compare".into());
    }
    let again = common.switches.iter().any(|s| s == "again");
    let gates = common.switches.iter().any(|s| s == "gates");
    if gates && sub != Some("status") {
        return Err("--gates belongs to plan status".into());
    }
    if again && sub != Some("use") {
        return Err("--again belongs to plan use".into());
    }
    if from.is_some() && sub != Some("set") {
        return Err("--from belongs to plan set".into());
    }
    if (reason.is_some() || by.is_some()) && !matches!(sub, Some("skip" | "repin")) {
        return Err("--reason and --by belong to plan skip, plan repin and plan revise".into());
    }
    let premise = selection(common, sub)?;
    let verb = match positional {
        [s, name] if s == "set" && from.is_none() => PlanVerb::Set {
            template: Some(name.clone()),
            from: None,
            run,
            repo,
        },
        [s] if s == "set" && from.is_some() => PlanVerb::Set {
            template: None,
            from,
            run,
            repo,
        },
        [s, name] if s == "use" => PlanVerb::Use {
            template: name.clone(),
            again,
            run,
            repo,
        },
        [s] if s == "status" => PlanVerb::Status { run, repo, gates },
        [s] if s == "advance" => PlanVerb::Advance { run, repo },
        [s] if s == "again" => PlanVerb::Again { run, repo },
        [s] if s == "skip" => PlanVerb::Skip {
            reason: reason.ok_or("plan skip needs --reason TEXT")?,
            by: by.ok_or("plan skip needs --by WHO")?,
            run,
            repo,
        },
        [s] if s == "repin" => PlanVerb::Repin {
            reason: reason.ok_or("plan repin needs --reason TEXT")?,
            by: by.ok_or("plan repin needs --by WHO")?,
            run,
            repo,
            premise,
        },
        _ => return Err(USAGE.into()),
    };
    Ok(Verb::Plan(verb))
}

fn comparison(common: &Common, args: &[String]) -> Result<Verb, String> {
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

/// `plan repin --premise ID --step PATH --revision REV` (#327): all three
/// or none; never on another verb.
fn selection(common: &Common, sub: Option<&str>) -> Result<Option<Selection>, String> {
    let premise = get(common, "premise");
    let revision = get(common, "revision");
    match (common.steps.as_slice(), premise, revision) {
        ([], None, None) => Ok(None),
        _ if sub != Some("repin") => Err(
            "--step belongs to plan repin or plan revise; --premise and --revision to plan repin"
                .into(),
        ),
        ([step], Some(premise), Some(revision)) => Ok(Some(Selection {
            step: step.clone(),
            premise,
            revision,
        })),
        _ => Err("plan repin --premise needs --step PATH, --premise ID and --revision REV".into()),
    }
}

#[cfg(test)]
mod tests {
    use writfold_kb::Verb;
    use writfold_kb::plan::PlanVerb;

    fn verb(args: &str) -> Result<Verb, String> {
        let args: Vec<String> = args.split(' ').map(str::to_owned).collect();
        super::super::args::verb_of(&args)
    }

    #[test]
    fn only_an_explicit_historical_pair() -> Result<(), String> {
        let line = "plan compare fix#1/loop --gate unit --round 3 --run r --at HEAD";
        assert!(matches!(verb(line)?, Verb::At { commit, verb }
            if commit == "HEAD" && matches!(*verb, Verb::Plan(PlanVerb::Compare(ref q))
            if q.run == "r" && q.gate == "unit" && q.parent == "fix#1/loop" && q.round == 3)));
        for bad in [
            "plan status --at HEAD",
            "plan again --at HEAD",
            "plan set fix --at HEAD",
            "plan status --gate x",
            "plan again --round 3",
            "plan use x --gate g",
            "plan compare p --gate g --round 1 --run r --at HEAD",
            "plan compare p --gate g --round 3 --run ../r --at HEAD",
            "plan compare p --gate g --round 3 --run r",
        ] {
            assert!(verb(bad).is_err(), "{bad}");
        }
        for extra in [
            "--gates",
            "--repo .",
            "--again",
            "--round 2",
            "--from t",
            "--by me",
        ] {
            assert!(verb(&format!("{line} {extra}")).is_err(), "{extra}");
        }
        Ok(())
    }

    #[test]
    fn plan_verbs() -> Result<(), String> {
        assert!(matches!(
            verb("plan set change --run r1")?,
            Verb::Plan(PlanVerb::Set { template: Some(ref t), run: Some(_), .. }) if t == "change"
        ));
        assert!(matches!(
            verb("plan set --from plan.toml")?,
            Verb::Plan(PlanVerb::Set {
                template: None,
                from: Some(_),
                ..
            })
        ));
        assert!(matches!(
            verb("plan use review --again")?,
            Verb::Plan(PlanVerb::Use { ref template, again: true, .. }) if template == "review"
        ));
        assert!(matches!(
            verb("plan use review")?,
            Verb::Plan(PlanVerb::Use { again: false, .. })
        ));
        assert!(matches!(
            verb("plan status")?,
            Verb::Plan(PlanVerb::Status { gates: false, .. })
        ));
        assert!(matches!(
            verb("plan status --gates")?,
            Verb::Plan(PlanVerb::Status { gates: true, .. })
        ));
        assert!(matches!(
            verb("plan advance --repo .")?,
            Verb::Plan(PlanVerb::Advance { repo: Some(_), .. })
        ));
        assert!(matches!(
            verb("plan skip --reason later --by me")?,
            Verb::Plan(PlanVerb::Skip { ref reason, .. }) if reason == "later"
        ));
        assert!(matches!(
            verb("plan repin --reason stricter --by me --run r1")?,
            Verb::Plan(PlanVerb::Repin { ref reason, ref by, run: Some(_), .. })
                if reason == "stricter" && by == "me"
        ));
        for bad in [
            "plan repin",
            "plan repin --reason x",
            "plan repin --by me",
            "plan repin now --reason x --by me",
            "plan repin --reason x --by me --premise D-1",
            "plan repin --reason x --by me --step a#1/b --revision 0123abcd",
            "plan skip --reason x --by me --premise D-1 --step a#1/b --revision 0123abcd",
            "plan",
            "plan set",
            "plan set a b",
            "plan set a --from f",
            "plan use",
            "plan use a b",
            "plan use a --from f",
            "plan set a --again",
            "plan status --from f",
            "plan advance --by me",
            "plan skip --reason x",
            "plan skip --by me",
            "plan advance x",
            "plan status --note x",
            "plan sing",
            "plan advance --gates",
            "plan set change --gates",
        ] {
            assert!(verb(bad).is_err(), "{bad}");
        }
        Ok(())
    }
}

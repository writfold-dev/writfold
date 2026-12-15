//! Keep every proposed path for the permutation check, in destination order.
use super::{Common, PathBuf, PlanVerb, USAGE, Verb, get};

fn coordinate(value: &str) -> bool {
    !value.trim().is_empty() && !value.chars().any(char::is_control)
}

pub(super) fn verb(common: &Common, args: &[String]) -> Result<Verb, String> {
    if args.len() != 1
        || common.cursor.is_some()
        || common.at.is_some()
        || !common.switches.is_empty()
        || common
            .values
            .keys()
            .any(|k| !matches!(k.as_str(), "run" | "repo" | "parent" | "reason" | "by"))
    {
        return Err(USAGE.into());
    }
    let need = |name: &str| {
        get(common, name)
            .filter(|s| coordinate(s))
            .ok_or_else(|| format!("plan revise needs --{name}"))
    };
    if common.steps.is_empty() || common.steps.iter().any(|s| !coordinate(s)) {
        return Err("plan revise needs --step PATH for every open step".into());
    }
    Ok(Verb::Plan(PlanVerb::Revise {
        run: need("run")?,
        parent: need("parent")?,
        reason: need("reason")?,
        by: need("by")?,
        steps: common.steps.clone(),
        repo: get(common, "repo").map(PathBuf::from),
    }))
}

#[cfg(test)]
mod tests {
    use super::{PathBuf, PlanVerb, Verb};
    use crate::kb::args::verb_of;

    fn parse(line: &str) -> Result<Verb, String> {
        verb_of(
            &line
                .split(' ')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        )
    }

    const LINE: &str = "plan revise --run r --parent p --by me --reason why --step a#1/z";

    #[test]
    fn preserves_occurrences_without_splitting_sorting_or_deduplication() -> Result<(), String> {
        let parsed = parse(&format!("{LINE} --step a#1/a,b --repo . --step a#1/z"))?;
        assert!(
            matches!(parsed, Verb::Plan(PlanVerb::Revise { run, parent, by, reason, steps, repo })
            if run == "r" && parent == "p" && by == "me" && reason == "why"
            && repo == Some(PathBuf::from(".")) && steps == ["a#1/z", "a#1/a,b", "a#1/z"])
        );
        Ok(())
    }

    #[test]
    fn needs_explicit_nonempty_coordinates() {
        for pair in [
            "--run r",
            "--parent p",
            "--by me",
            "--reason why",
            "--step a#1/z",
        ] {
            let flag = pair.split_once(' ').map_or(pair, |(name, _)| name);
            for replacement in [String::new(), format!("{flag}="), format!("{flag}=a\nb")] {
                let line = LINE.replace(pair, &replacement);
                assert!(parse(&line).is_err(), "{line}");
            }
        }
    }

    #[test]
    fn only_revise_accepts_parent_and_multiple_steps() -> Result<(), String> {
        for extra in [
            "name",
            "--gates",
            "--gate g",
            "--round 2",
            "--again",
            "--from file",
            "--premise x",
            "--revision rev",
            "--at HEAD",
            "--cursor abc",
            "--run other",
            "--parent second",
            "--step=",
        ] {
            assert!(parse(&format!("{LINE} {extra}")).is_err(), "{extra}");
        }
        let repin = "plan repin --reason why --by me --step a#1/z --premise x --revision rev";
        assert!(
            matches!(parse(repin)?, Verb::Plan(PlanVerb::Repin { premise: Some(p), .. }) if p.step == "a#1/z")
        );
        assert!(parse(&format!("{repin} --step a#1/a")).is_err());
        assert!(parse("plan status --parent p").is_err());
        assert!(parse("plan compare p --run r --gate g --round 2 --at HEAD --step x").is_err());
        assert!(parse("gate status --step x").is_err());
        Ok(())
    }
}

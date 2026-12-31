//! `propose flow ID --from FILE [--reason TEXT] [--session S] [--run ID] [--tracked|--local]`
//! (#1888): parsing only; validation and queuing live in `writfold-kb`.
use super::args::Common;
use super::proposals::SESSION_ENV;
use super::writes::{get, switch};
use std::path::PathBuf;
use writfold_kb::proposal::{ProposalVerb, ProposeFlow, Store};

pub const USAGE: &str = "usage: propose flow ID --from FILE [--reason TEXT] [--session ID] [--run ID] [--tracked|--local]";

const OWN: [&str; 6] = ["from", "reason", "session", "run", "tracked", "local"];

/// Parse `propose flow …` into a typed verb.
pub fn verb(common: &Common, rest: &[String]) -> Result<ProposalVerb, String> {
    let mut given = common.values.keys().chain(common.switches.iter());
    if let Some(flag) = given.find(|f| !OWN.contains(&f.as_str())) {
        return Err(format!("propose flow does not take --{flag}"));
    }
    if common.project.is_some() {
        return Err("propose flow does not take --project".into());
    }
    let store = match (switch(common, "tracked"), switch(common, "local")) {
        (true, true) => return Err("propose takes --tracked or --local, not both".into()),
        (true, false) => Some(Store::Tracked),
        (false, true) => Some(Store::Local),
        (false, false) => None,
    };
    let [flow] = rest else {
        return Err(USAGE.into());
    };
    let from = get(common, "from").map(PathBuf::from).ok_or(USAGE)?;
    Ok(ProposalVerb::Flow(Box::new(ProposeFlow {
        flow: flow.clone(),
        from,
        reason: get(common, "reason"),
        session: get(common, "session")
            .or_else(|| std::env::var(SESSION_ENV).ok())
            .filter(|s| !s.is_empty()),
        run: get(common, "run"),
        store,
    })))
}

#[cfg(test)]
mod tests {
    use writfold_kb::Verb;
    use writfold_kb::proposal::{ProposalVerb, Store};

    fn verb(args: &[&str]) -> Result<Verb, String> {
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        super::super::args::verb_of(&args)
    }

    #[test]
    fn propose_flow_parses_and_refuses_other_flags() -> Result<(), String> {
        let made = verb(&[
            "propose",
            "flow",
            "learn",
            "--from",
            "draft.toml",
            "--reason",
            "add lint gate",
            "--tracked",
        ])?;
        assert!(matches!(&made, Verb::Proposal(ProposalVerb::Flow(p))
            if p.flow == "learn"
                && p.from.to_str() == Some("draft.toml")
                && p.reason.as_deref() == Some("add lint gate")
                && p.store == Some(Store::Tracked)));
        assert!(verb(&["propose", "flow", "learn"]).is_err());
        assert!(verb(&["propose", "flow", "--from", "draft.toml"]).is_err());
        assert!(
            verb(&[
                "propose",
                "flow",
                "learn",
                "--from",
                "draft.toml",
                "--title",
                "x"
            ])
            .is_err()
        );
        assert!(verb(&["propose", "ticket", "AB-1", "--title", "t", "--from", "x"]).is_err());
        Ok(())
    }
}

//! `propose alias TARGET --phrase P` (#22): parsing only; the lookup,
//! the decision and the local queue live in `writfold-kb`.
use super::args::Common;
use super::proposals::SESSION_ENV;
use super::writes::{get, switch};
use writfold_kb::proposal::{ProposalVerb, ProposeAlias};

pub const USAGE: &str = "usage: propose alias TARGET --phrase PHRASE [--session ID]";

/// The flags `propose alias` takes; `--local` is its only store and may
/// be said.
const OWN: [&str; 3] = ["phrase", "session", "local"];

/// The typed verb, or why the line is not one.
pub fn verb(common: &Common, rest: &[String]) -> Result<ProposalVerb, String> {
    if switch(common, "tracked") {
        return Err(
            "propose alias is local only (the phrase stays out of tracked files until accepted): --tracked does not apply".into(),
        );
    }
    let mut given = common.values.keys().chain(common.switches.iter());
    if let Some(flag) = given.find(|f| !OWN.contains(&f.as_str())) {
        return Err(format!("propose alias does not take --{flag}"));
    }
    if common.project.is_some() {
        return Err("propose alias does not take --project".into());
    }
    let [target] = rest else {
        return Err(USAGE.into());
    };
    let phrase = get(common, "phrase").ok_or(USAGE)?;
    Ok(ProposalVerb::Alias(Box::new(ProposeAlias {
        target: target.clone(),
        phrase,
        session: get(common, "session")
            .or_else(|| std::env::var(SESSION_ENV).ok())
            .filter(|s| !s.is_empty()),
    })))
}

#[cfg(test)]
mod tests {
    use writfold_kb::Verb;
    use writfold_kb::proposal::ProposalVerb;

    fn verb(args: &[&str]) -> Result<Verb, String> {
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        super::super::args::verb_of(&args)
    }

    #[test]
    fn propose_alias_parses_and_refuses_other_flags() -> Result<(), String> {
        let made = verb(&[
            "propose",
            "alias",
            "HBR-101",
            "--phrase",
            "slow ledger flush",
        ])?;
        assert!(matches!(&made, Verb::Proposal(ProposalVerb::Alias(p))
            if p.target == "HBR-101" && p.phrase == "slow ledger flush"));
        assert!(verb(&["propose", "alias", "HBR-101", "--phrase", "x", "--tracked"]).is_err());
        assert!(
            verb(&[
                "propose", "alias", "HBR-101", "--phrase", "x", "--title", "t"
            ])
            .is_err()
        );
        assert!(verb(&["propose", "alias", "HBR-101"]).is_err());
        assert!(verb(&["propose", "alias", "--phrase", "x"]).is_err());
        assert!(verb(&["propose", "ticket", "AB-1", "--title", "t", "--phrase", "x"]).is_err());
        assert!(verb(&["record", "ticket", "AB-1", "--title", "t", "--phrase", "x"]).is_err());
        Ok(())
    }
}

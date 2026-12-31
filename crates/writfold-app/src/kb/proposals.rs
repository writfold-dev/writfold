//! `propose …`, `proposals list|show|accept|drop`, `check` and `init`: parsing
//! only; the queue and the composed check live in `writfold-kb`.
use super::args::Common;
use super::writes::{get, record, switch};
use writfold_kb::Verb;
use writfold_kb::proposal::{ProposalVerb, Propose, Store};

/// The environment variable naming the session when `--session` is not
/// given.
pub const SESSION_ENV: &str = "WRITFOLD_SESSION";

/// `propose`'s switches: which store to write.
pub const SWITCHES: [&str; 2] = ["tracked", "local"];

/// Flags here that take a value: `policy --paths GATE`.
pub const VALUES: [&str; 7] = [
    "paths", "input", "out", "retry-of", "manifest", "rel", "phrase",
];

pub const AGENT: &str = "usage: agent inspect <id> [--repo DIR] | agent prepare <id> --input FILE --out DIR [--for GATE.ITEM] [--retry-of ID] [--by WHO] [--run ID] [--repo DIR]";

/// `agent inspect|prepare <id>`.
fn agent(sub: &str, id: &str, common: &Common) -> Result<Verb, String> {
    use writfold_kb::agents::{AgentVerb, Inspect, prepare::Prepare};
    let path = |key: &str| get(common, key).map(std::path::PathBuf::from);
    let only = |keys: &[&str]| {
        (common.values.keys())
            .find(|k| !keys.contains(&k.as_str()))
            .cloned()
    };
    let verb = match sub {
        "inspect" => match only(&["repo"]) {
            Some(flag) => return Err(format!("--{flag} does not apply to agent inspect")),
            None => AgentVerb::Inspect(Inspect {
                id: id.to_owned(),
                repo: path("repo"),
            }),
        },
        "prepare" => AgentVerb::Prepare(Prepare {
            id: id.to_owned(),
            input: path("input").ok_or("agent prepare needs --input FILE")?,
            out: path("out").ok_or("agent prepare needs --out DIR")?,
            retry_of: get(common, "retry-of"),
            by: get(common, "by"),
            run: get(common, "run"),
            repo: path("repo"),
            for_item: get(common, "for"),
        }),
        _ => return Err(AGENT.into()),
    };
    Ok(Verb::Agent(verb))
}

/// The write flags each verb here accepts.
pub fn allowed(verb: &str) -> &'static [&'static str] {
    match verb {
        "propose" => super::kinds::PROPOSE_ALIAS.as_slice(),
        "lint" => &["repo", "deny-warnings", "records"],
        "agent" => &["repo", "input", "out", "retry-of", "by", "run", "for"],
        "init" => &["example", "dry-run"],
        "migrate" => &["dry-run"],
        "sync" => &["quiet", "publish", "allow-push", "child"],
        "policy" => &["paths", "use"],
        "impact" => &["manifest", "rel"],
        "context" | "path" => &["rel"],
        _ => &[],
    }
}

/// The typed verb for `propose`, `proposals` and `check`; `None` for every
/// other verb.
pub fn verb(name: &str, common: &Common, positional: &[String]) -> Option<Result<Verb, String>> {
    let verb = match (name, positional) {
        ("propose", [kind, rest @ ..]) if kind == "alias" => super::propose_alias::verb(common, rest),
        ("propose", [kind, rest @ ..]) if kind == "flow" => super::propose_flow::verb(common, rest),
        ("propose", [_, ..]) if get(common, "phrase").is_some() => {
            Err("--phrase goes with propose alias".into())
        }
        ("propose", [_, ..]) if get(common, "from").is_some() || get(common, "reason").is_some() => {
            Err("--from and --reason go with propose flow".into())
        }
        ("propose", [kind, rest @ ..]) => (super::kinds::check("propose", kind, common))
            .and_then(|()| store(common))
            .and_then(|store| {
                record(kind, common, rest).map(|write| {
                    ProposalVerb::Propose(Box::new(Propose {
                        write,
                        session: get(common, "session")
                            .or_else(|| std::env::var(SESSION_ENV).ok())
                            .filter(|s| !s.is_empty()),
                        run: get(common, "run"),
                        store,
                    }))
                })
            }),
        ("propose", []) => {
            Err("usage: propose ticket|decision|link|investigation … (as record) | propose alias TARGET --phrase PHRASE | propose flow ID --from FILE [--reason TEXT]".into())
        }
        ("proposals", [] | [_]) => {
            let sub = positional.first().map_or("list", String::as_str);
            match sub {
                "list" => Ok(ProposalVerb::List),
                _ => Err("usage: proposals list | proposals show|accept|drop <id>".into()),
            }
        }
        ("proposals", [sub, id]) => match sub.as_str() {
            "show" => Ok(ProposalVerb::Show { id: id.clone() }),
            "accept" => Ok(ProposalVerb::Accept { id: id.clone() }),
            "drop" => Ok(ProposalVerb::Drop { id: id.clone() }),
            other => Err(format!("unknown proposals subcommand {other}")),
        },
        ("proposals", _) => Err("proposals: too many arguments".into()),
        ("lint", paths) => {
            let records = switch(common, "records");
            let rename = switch(common, "rename");
            let write = switch(common, "write");
            if write && !rename {
                return Some(Err("lint: --write requires --rename".into()));
            }
            if rename && !records {
                return Some(Err("lint: --rename requires --records".into()));
            }
            return Some(Ok(Verb::Lint {
                paths: paths.iter().map(std::path::PathBuf::from).collect(),
                repo: get(common, "repo").map(std::path::PathBuf::from),
                deny_warnings: switch(common, "deny-warnings"),
                records,
                rename: rename.then_some(write),
            }));
        }
        ("agent", [sub, id]) => return Some(agent(sub, id, common)),
        ("agent", _) => return Some(Err(AGENT.into())),
        _ => return setup_or_policy(name, common, positional),
    };
    Some(verb.map(Verb::Proposal))
}

fn setup_or_policy(
    name: &str,
    common: &Common,
    positional: &[String],
) -> Option<Result<Verb, String>> {
    Some(match (name, positional) {
        ("check", []) => Ok(Verb::Check { scope: None }),
        ("check", [scope]) => Ok(Verb::Check {
            scope: Some(scope.clone()),
        }),
        ("check", _) => Err("check takes at most one project or path".into()),
        ("init", [] | [_]) => Ok(Verb::Init(writfold_kb::init::Init {
            dir: positional.first().map(std::path::PathBuf::from),
            example: get(common, "example"),
            dry_run: switch(common, "dry-run"),
        })),
        ("init", _) => Err("init takes at most one directory".into()),
        ("migrate", []) => Ok(Verb::Migrate {
            dry_run: switch(common, "dry-run"),
        }),
        ("migrate", _) => Err("migrate takes no arguments (only --dry-run)".into()),
        ("sync", []) => Ok(Verb::Sync(writfold_kb::sync::SyncOptions {
            quiet: switch(common, "quiet"),
            publish: get(common, "publish"),
            allow_push: switch(common, "allow-push"),
            child: switch(common, "child"),
            ..Default::default()
        })),
        ("sync", _) => {
            Err("sync takes no arguments (only --quiet, --publish COMMIT, or --allow-push)".into())
        }
        ("policy", []) => match (get(common, "paths"), switch(common, "use")) {
            (Some(_), true) => Err("policy takes --paths GATE or --use, not both".into()),
            (Some(gate), false) => Ok(Verb::Policy(writfold_kb::PolicyVerb::Paths { gate })),
            (None, true) => Ok(Verb::Policy(writfold_kb::PolicyVerb::Use)),
            (None, false) => Ok(Verb::Policy(writfold_kb::PolicyVerb::Show)),
        },
        ("policy", _) => Err("policy takes no arguments (but --paths GATE or --use)".into()),
        _ => return None,
    })
}

/// `--tracked` or `--local` (not both); neither: the KB's default.
fn store(common: &Common) -> Result<Option<Store>, String> {
    match (switch(common, "tracked"), switch(common, "local")) {
        (true, true) => Err("propose takes --tracked or --local, not both".into()),
        (true, false) => Ok(Some(Store::Tracked)),
        (false, true) => Ok(Some(Store::Local)),
        (false, false) => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use writfold_kb::Verb;
    use writfold_kb::proposal::{ProposalVerb, Store};
    use writfold_kb::write::Write;

    fn verb(args: &str) -> Result<Verb, String> {
        let args: Vec<String> = args.split(' ').map(str::to_owned).collect();
        super::super::args::verb_of(&args)
    }

    #[test]
    fn proposal_verbs() -> Result<(), String> {
        let made = verb("propose ticket AB-1 --title t --assets a --session s1 --run r")?;
        assert!(matches!(&made, Verb::Proposal(ProposalVerb::Propose(p))
            if p.session.as_deref() == Some("s1") && p.run.as_deref() == Some("r")
                && p.store.is_none()
                && matches!(&p.write, Write::Ticket(t) if t.assets == ["a"])));
        let tracked = verb("propose ticket AB-1 --title t --assets a --tracked")?;
        assert!(matches!(&tracked, Verb::Proposal(ProposalVerb::Propose(p))
            if p.store == Some(Store::Tracked)));
        let local = verb("propose ticket AB-1 --title t --assets a --local")?;
        assert!(matches!(&local, Verb::Proposal(ProposalVerb::Propose(p))
            if p.store == Some(Store::Local)));
        assert!(verb("propose ticket AB-1 --title t --tracked --local").is_err());
        assert!(verb("record ticket AB-1 --title t --tracked").is_err());
        let decision = verb("propose decision --title t --target-source s --project p")?;
        assert!(matches!(&decision, Verb::Proposal(ProposalVerb::Propose(p))
            if matches!(&p.write, Write::Decision(d) if d.project.as_deref() == Some("p"))));
        assert!(matches!(
            verb("proposals")?,
            Verb::Proposal(ProposalVerb::List)
        ));
        assert!(matches!(
            verb("proposals accept 0123")?,
            Verb::Proposal(ProposalVerb::Accept { .. })
        ));
        assert!(verb("proposals accept").is_err());
        assert!(verb("proposals list --session s").is_err());
        assert!(verb("record ticket AB-1 --title t --session s").is_err());
        assert!(verb("propose status AB-1").is_err());
        assert!(matches!(verb("check")?, Verb::Check { scope: None }));
        assert!(matches!(
            verb("check harbor")?,
            Verb::Check { scope: Some(_) }
        ));
        assert!(verb("check a b").is_err());
        Ok(())
    }

    #[test]
    fn an_unknown_agent_verb_is_answered_with_the_verbs_there_are() {
        let said = verb("agent view reviewer").map(|_| ());
        assert_eq!(said, Err(super::AGENT.to_owned()));
        assert!(!super::AGENT.contains("view"));
    }

    #[test]
    fn init_and_policy_verbs() -> Result<(), String> {
        let init = verb("init sub --example research-policy --dry-run")?;
        assert!(matches!(&init, Verb::Init(i)
            if i.dry_run && i.example.as_deref() == Some("research-policy")
                && i.dir == Some(PathBuf::from("sub"))));
        assert!(matches!(verb("init")?, Verb::Init(i) if !i.dry_run && i.dir.is_none()));
        assert!(verb("init a b").is_err());
        assert!(matches!(
            verb("policy")?,
            Verb::Policy(writfold_kb::PolicyVerb::Show)
        ));
        assert!(matches!(
            verb("policy --paths unit")?,
            Verb::Policy(writfold_kb::PolicyVerb::Paths { gate }) if gate == "unit"
        ));
        assert!(verb("policy x").is_err());
        Ok(())
    }
}

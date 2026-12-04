//! `agent view [--run RUN] [--repo DIR] [--from NODE --rel REL [--to NODE]]`
//! (#358): parsing only; the view and its question live in `writfold-kb`.
use super::args::Common;
use super::writes::get;
use writfold_kb::Verb;
use writfold_kb::agents::AgentVerb;
use writfold_kb::execution::ask::Question;
use writfold_kb::execution::verb::ViewVerb;

/// The flags `agent view` takes.
const FLAGS: [&str; 5] = ["run", "repo", "from", "rel", "to"];

/// `agent view`'s typed verb.
pub fn verb(common: &Common) -> Result<Verb, String> {
    if let Some(flag) = (common.values.keys()).find(|k| !FLAGS.contains(&k.as_str())) {
        return Err(format!("--{flag} does not apply to agent view"));
    }
    let question = match (get(common, "from"), get(common, "rel")) {
        (Some(from), Some(rel)) => Some(Question {
            from,
            rel,
            to: get(common, "to"),
        }),
        (None, None) if get(common, "to").is_none() => None,
        _ => {
            return Err(
                "agent view asks with --from NODE and --rel REL together (--to NODE with them)"
                    .into(),
            );
        }
    };
    Ok(Verb::Agent(AgentVerb::View(ViewVerb {
        run: get(common, "run"),
        repo: get(common, "repo").map(std::path::PathBuf::from),
        question,
    })))
}

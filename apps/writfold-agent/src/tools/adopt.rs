//! `adopt AGENT` (#526): apply a child's sealed commit to this agent's own
//! tree. A write call: it is judged at pre-tool like `edit`, and the engine
//! has already asked the proved `native::fleet::taking` whether the caller
//! may take this child's work. What is left here is Git: the base is still
//! an ancestor, no touched path changed since, and the patch applies whole
//! or not at all (`Trees::take`, which asks `native::fleet::adopt`).
use super::failed;
use crate::{seen::Seen, trees::Trees};
use std::path::PathBuf;
use writfold_harness::claim::Claims;
use writfold_harness::id::AgentId;
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool};
use writfold_harness::wants::Want;
use writfold_harness::wants::{Places, Wants};

pub struct Adopt {
    /// The session's tree: where an adopted commit lands.
    pub tree: PathBuf,
    pub trees: Trees,
    pub seen: Seen,
}

impl Tool for Adopt {
    fn name(&self) -> &'static str {
        "adopt"
    }

    fn kind(&self) -> Kind {
        Kind::Write
    }

    fn effects(&self, _: AgentId, _: &Call, _: &dyn Places) -> Result<Wants, String> {
        Ok(Wants::one(writfold_harness::wants::Act::Write))
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, _progress: &mut dyn FnMut(&str)) -> Outcome {
        if let Err(why) = claims.act(Want::tree(writfold_harness::wants::Act::Write)) {
            return failed(why);
        }
        let Ok(child) = call.args.trim().parse::<u32>() else {
            return failed("adopt: the engine names the child by number".into());
        };
        let into = match self.trees.root(call.agent, &self.tree) {
            Ok(into) => into,
            Err(why) => return failed(why),
        };
        match self.trees.take(AgentId(child), &into) {
            Ok(paths) => {
                for path in &paths {
                    // Something other than `edit` changed it: no earlier
                    // read of it is current any more.
                    self.seen.moved(&into.join(path));
                }
                Outcome {
                    pictures: Vec::new(),
                    did: Vec::new(),
                    status: Status::Ok,
                    text: format!(
                        "adopted {}: {} path(s) changed in your tree: {}\n",
                        call.subject,
                        paths.len(),
                        paths.join(", ")
                    ),
                    receipt: Receipt {
                        record: None,
                        source: None,
                        coverage: Coverage::Unknown,
                        lines: None,
                    },
                }
            }
            Err(why) => failed(format!("adopt: {} is not adopted: {why}", call.subject)),
        }
    }
}

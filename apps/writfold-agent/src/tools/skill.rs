//! `skill ID`: load a declared skill (#466). Its instructions come back
//! with their digest; a skill that names a plan template has it spliced
//! into the run's plan by Core's `kb plan use`, which is idempotent. A
//! splice changes the plan, so it needs that right of whoever loads the
//! skill; without it the text comes back and the plan is left (#1487). The
//! post-tool site records the call as a `skill` event, which is what a
//! `saw:skill:<id>` requirement reads.
use super::{Kb, failed};
use crate::skills::{Loaded, Skills};
use writfold_harness::claim::Claims;
use writfold_harness::id::AgentId;
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool};
use writfold_harness::wants::{Act, Places, Want, Wants};

pub struct Skill {
    pub skills: Skills,
    pub kb: Kb,
}

impl Skill {
    /// The session's skills, with a `kb` of their own for a plan's splice:
    /// it runs no gate, so it is given no rights.
    pub fn of(
        root: &std::path::Path,
        cwd: &std::path::Path,
        session: &str,
        trees: &crate::trees::Trees,
    ) -> Self {
        Self {
            skills: Skills::open(root, cwd),
            kb: Kb {
                kb: root.to_path_buf(),
                cwd: cwd.to_path_buf(),
                session: session.to_owned(),
                trees: trees.clone(),
                roots: Default::default(),
                stops: Default::default(),
                names: Default::default(),
            },
        }
    }

    /// The skill's text as the model is given it, and its plan, when it
    /// names one, spliced if the call holds the plan.
    pub fn outcome(&self, loaded: &Loaded, call: &Call, claims: &Claims<'_>) -> Outcome {
        let short = loaded.digest.get(..12).unwrap_or(&loaded.digest);
        let mut text = format!(
            "{}\n# skill={} digest={}",
            loaded.text.trim_end(),
            loaded.id,
            loaded.digest
        );
        let mut status = Status::Ok;
        let plan_held = Want::tree(Act::Plan);
        if let Some(plan) = loaded.plan.as_ref().filter(|_| !claims.holds(&plan_held)) {
            text.push_str(&format!(
                "\n# plan {plan}: not spliced: this agent has no right to change the plan"
            ));
        } else if let Some(plan) = &loaded.plan {
            if let Err(why) = claims.act(plan_held) {
                return failed(why);
            }
            let splice = Call {
                tool: "kb".into(),
                kind: Kind::Kb,
                subject: format!("plan use {plan}"),
                args: String::new(),
                ..call.clone()
            };
            let done = crate::tools::hosted(&self.kb, &splice, writfold_harness::wants::Act::Plan);
            text.push_str(&format!("\n# plan {plan}:\n{}", done.text));
            status = done.status;
        }
        Outcome {
            pictures: Vec::new(),
            did: Vec::new(),
            status,
            text,
            receipt: Receipt {
                record: None,
                source: Some(format!("skill:{}@{short}", loaded.id)),
                coverage: match status {
                    Status::Ok => Coverage::Whole,
                    _ => Coverage::Unknown,
                },
                lines: None,
            },
        }
    }
}

impl Tool for Skill {
    fn name(&self) -> &'static str {
        "skill"
    }

    fn kind(&self) -> Kind {
        Kind::Skill
    }

    /// A skill that names a plan would change it too: held for an agent
    /// with that right, and left out for one without, which still loads.
    fn effects(&self, _: AgentId, call: &Call, _: &dyn Places) -> Result<Wants, String> {
        let mut wants = Wants::one(Act::Skill);
        let loaded = self.skills.load(call.subject.trim());
        if loaded.is_ok_and(|loaded| loaded.plan.is_some()) {
            wants.would.push(Want::tree(Act::Plan));
        }
        Ok(wants)
    }

    fn run(&self, call: &Call, claims: &Claims<'_>, _progress: &mut dyn FnMut(&str)) -> Outcome {
        if let Err(why) = claims.act(Want::tree(Act::Skill)) {
            return failed(why);
        }
        match self.skills.load(call.subject.trim()) {
            Ok(loaded) => self.outcome(&loaded, call, claims),
            Err(why) => failed(why),
        }
    }
}

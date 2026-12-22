//! `skill ID`: load a declared skill (#466). Its instructions come back
//! with their digest; a skill that names a plan template has it spliced
//! into the run's plan by Core's `kb plan use`, which is idempotent. The
//! post-tool site records the call as a `skill` event, which is what a
//! `saw:skill:<id>` requirement reads.
use super::{Kb, failed};
use crate::skills::{Loaded, Skills};
use writfold_harness::tool::{Call, Coverage, Kind, Outcome, Receipt, Status, Tool};

pub struct Skill {
    pub skills: Skills,
    pub kb: Kb,
}

impl Skill {
    /// The skill's text as the model is given it, and whether its plan,
    /// when it names one, was spliced.
    pub fn outcome(&self, loaded: &Loaded, call: &Call) -> Outcome {
        let short = loaded.digest.get(..12).unwrap_or(&loaded.digest);
        let mut text = format!(
            "{}\n# skill={} digest={}",
            loaded.text.trim_end(),
            loaded.id,
            loaded.digest
        );
        let mut status = Status::Ok;
        if let Some(plan) = &loaded.plan {
            let splice = Call {
                tool: "kb".into(),
                kind: Kind::Kb,
                subject: format!("plan use {plan}"),
                args: String::new(),
                ..call.clone()
            };
            let done = self.kb.run(&splice, &mut |_| {});
            text.push_str(&format!("\n# plan {plan}:\n{}", done.text));
            status = done.status;
        }
        Outcome {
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

    fn run(&self, call: &Call, _progress: &mut dyn FnMut(&str)) -> Outcome {
        match self.skills.load(call.subject.trim()) {
            Ok(loaded) => self.outcome(&loaded, call),
            Err(why) => failed(why),
        }
    }
}

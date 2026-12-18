//! The harness's real tools (#483): `read` a file or a line range of the
//! work tree, `edit`, one exact replacement in a file read at its present
//! bytes (#455), `kb`, one Core verb line run in process, and `skill`, a
//! declared skill loaded by ID (#466). Each performs
//! its effect and nothing else; whether it may run was decided at its
//! site, and what its result may claim is the proved `native::receipt`
//! (#468). Tested-only adapters: file and Git IO, argument splitting.
mod edit;
mod kb;
mod read;
mod skill;

pub use edit::Edit;
pub use kb::Kb;
pub use read::Read;
pub use skill::Skill;
use writfold_harness::{
    port::Tools,
    tool::{Coverage, Outcome, Receipt, Status, Tool},
};

fn failed(text: String) -> Outcome {
    Outcome {
        status: Status::Error,
        text,
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
    }
}

/// The session's tools: exactly `read`, `edit`, `kb` and `skill`.
pub struct CoreTools {
    pub read: Read,
    pub edit: Edit,
    pub kb: Kb,
    pub skill: Skill,
}

impl Tools for CoreTools {
    fn find(&self, name: &str) -> Option<&dyn Tool> {
        match name {
            "read" => Some(&self.read),
            "edit" => Some(&self.edit),
            "kb" => Some(&self.kb),
            "skill" => Some(&self.skill),
            _ => None,
        }
    }
}

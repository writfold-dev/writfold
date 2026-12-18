//! The harness's real tools (#483): `read` a file or a line range of the
//! work tree, and `kb`, one Core verb line run in process. Each performs
//! its effect and nothing else; whether it may run was decided at its
//! site, and what its result may claim is the proved `native::receipt`
//! (#468). Tested-only adapters: file and Git IO, argument splitting.
mod kb;
mod read;

pub use kb::Kb;
pub use read::Read;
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

/// The session's tools: exactly `read` and `kb`.
pub struct CoreTools {
    pub read: Read,
    pub kb: Kb,
}

impl Tools for CoreTools {
    fn find(&self, name: &str) -> Option<&dyn Tool> {
        match name {
            "read" => Some(&self.read),
            "kb" => Some(&self.kb),
            _ => None,
        }
    }
}

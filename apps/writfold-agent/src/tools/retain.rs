//! Retained results (#534): output a tool cut is kept in the session's
//! private directory (`<git-dir>/writfold/results/<session>/<call>`, never
//! in the KB) and addressed `result:<call>`; `read result:<call> La-Lb`
//! returns it with a receipt. Tested-only file IO: what a read of it may
//! claim is the proved `native::receipt::cover`, as for any file.
use std::path::PathBuf;
use writfold_harness::id::CallId;

/// The most a tool retains of one result; what is past it is counted, not kept.
pub const RETAIN: usize = 8 * 1024 * 1024;

/// Where this session keeps what its tools cut. `None` keeps nothing.
#[derive(Clone, Debug, Default)]
pub struct Retained {
    pub dir: Option<PathBuf>,
    /// The session's journal, which `read agent:<id>` reads a transcript from.
    pub journal: Option<PathBuf>,
}

/// `agent:3` names agent 3's transcript.
pub fn agent_of(subject: &str) -> Option<writfold_harness::id::AgentId> {
    let id = subject.strip_prefix("agent:")?;
    id.parse().ok().map(writfold_harness::id::AgentId)
}

/// `result:7` names call 7's retained result.
pub fn call_of(subject: &str) -> Option<CallId> {
    let id = subject.strip_prefix("result:")?;
    id.parse().ok().map(CallId)
}

impl Retained {
    /// Where session `session` keeps its results, given the private Git directory.
    pub fn in_git_dir(git_dir: &std::path::Path, session: &str) -> Self {
        Self {
            dir: Some(git_dir.join("writfold").join("results").join(session)),
            journal: Some(crate::journal::path(git_dir, session)),
        }
    }

    /// Keep `bytes` as call `call`'s result; `false` when nothing was kept.
    pub fn keep(&self, call: CallId, bytes: &[u8]) -> bool {
        let Some(dir) = &self.dir else {
            return false;
        };
        std::fs::create_dir_all(dir).is_ok()
            && std::fs::write(dir.join(call.0.to_string()), bytes).is_ok()
    }

    /// An agent's transcript, folded from the session's journal as it is now.
    /// `Err` says why there is none.
    pub fn transcript(&self, agent: writfold_harness::id::AgentId) -> Result<Vec<u8>, String> {
        let Some(at) = &self.journal else {
            return Err("this session keeps no journal".to_owned());
        };
        let read = crate::journal::read(at)?.ok_or("this session has no journal yet")?;
        crate::journal::transcript::of(&read.rows, agent)
            .map(String::into_bytes)
            .ok_or_else(|| format!("the journal holds nothing of agent:{}", agent.0))
    }

    /// What was kept for `call`.
    pub fn get(&self, call: CallId) -> Option<Vec<u8>> {
        std::fs::read(self.dir.as_ref()?.join(call.0.to_string())).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_result_is_addressed_by_its_call_and_comes_back_exact() {
        assert_eq!(call_of("result:7"), Some(CallId(7)));
        for bad in ["result:", "result:x", "src/result:7", "result:-1"] {
            assert_eq!(call_of(bad), None, "{bad}");
        }
        let dir = std::env::temp_dir().join(format!("writfold-retain-{}", std::process::id()));
        let kept = Retained::in_git_dir(&dir, "s1");
        assert!(kept.keep(CallId(3), b"a\nb\n"));
        assert_eq!(kept.get(CallId(3)), Some(b"a\nb\n".to_vec()));
        assert_eq!(kept.get(CallId(4)), None);
        assert!(!Retained::default().keep(CallId(3), b"x"));
        drop(std::fs::remove_dir_all(&dir));
    }
}

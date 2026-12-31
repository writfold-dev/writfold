//! The digest of a call (#547): what an operator's approval names. The
//! engine only compares digests for equality. The host supplies the real
//! one (`Engine::with_digest`, SHA-256 in the agent); until it does, the
//! digest is the call's own length-prefixed bytes, which are equal exactly
//! when the calls are, so the engine holds no hash of its own.
use crate::tool::Call;

/// The digest function the host gives the engine.
pub type Digest = fn(&Call) -> String;

/// The engine's digest: the host's, or the canonical bytes until it gives one.
#[derive(Clone, Copy, Debug)]
pub struct Digester(pub Digest);

impl Default for Digester {
    fn default() -> Self {
        Digester(canonical)
    }
}

impl Digester {
    /// The digest of a call.
    pub fn of(self, call: &Call) -> String {
        (self.0)(call)
    }
}

/// The canonical bytes of a call: its tool, kind, subject and arguments,
/// each length-prefixed so no two calls share them. A host hashes these.
pub fn canonical(call: &Call) -> String {
    let mut out = String::new();
    for part in [
        call.tool.as_str(),
        &format!("{:?}", call.kind),
        &call.subject,
        &call.args,
        if call.net { "net" } else { "" },
    ] {
        out.push_str(&format!("{}:{part};", part.len()));
    }
    // What the folders resolved to is part of what an answer names.
    for folder in &call.shows {
        let part = format!("{}{}", if folder.write { "w" } else { "r" }, folder.path);
        out.push_str(&format!("{}:{part};", part.len()));
    }
    // The branch and the parent of a commit are part of what an answer names.
    if let Some(plan) = &call.commit {
        append_plan(&mut out, plan);
    }
    out
}

fn push_part(out: &mut String, part: &str) {
    out.push_str(&format!("{}:{part};", part.len()));
}

fn append_plan(out: &mut String, plan: &crate::event::PlannedCommit) {
    for part in [&plan.branch, &plan.parent] {
        push_part(out, part.as_deref().unwrap_or_default());
    }
    if let Some(push) = &plan.push {
        for part in [&push.remote, &push.branch, &push.tip] {
            push_part(out, part);
        }
    }
    if let Some(fwd) = &plan.forward {
        for part in [&fwd.folder, &fwd.branch, &fwd.from, &fwd.to] {
            push_part(out, part);
        }
    }
    if let Some(prop) = &plan.proposal {
        push_part(out, &prop.id);
        for file in &prop.files {
            push_part(out, &format!("{}:{}", file.path, file.places));
        }
        for row in &prop.diff {
            push_part(out, row);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{id::AgentId, id::CallId, tool::Kind};

    #[test]
    fn the_canonical_bytes_name_every_part_of_the_call() {
        let call = |subject: &str, args: &str| Call {
            net: false,
            shows: Vec::new(),
            commit: None,
            id: CallId(1),
            agent: AgentId::MAIN,
            tool: "run".into(),
            kind: Kind::Shell,
            subject: subject.into(),
            args: args.into(),
        };
        let base = canonical(&call("ls", "{}"));
        assert_ne!(base, canonical(&call("ls -l", "{}")));
        assert_ne!(base, canonical(&call("ls", "{\"outside\":true}")));
        assert_ne!(canonical(&call("a", "bc")), canonical(&call("ab", "c")));
        assert_eq!(base, canonical(&call("ls", "{}")));
    }
}

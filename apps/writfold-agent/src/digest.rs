//! The digest of a call (#547): SHA-256 of the engine's canonical bytes for
//! it. The engine only compares digests for equality; this is the one hash,
//! the audited `sha2`, and the box shows it and the journal records it.
use sha2::{Digest, Sha256};
use writfold_harness::tool::Call;

/// `sha256:` and the hex of the call's tool, kind, subject and arguments.
pub fn of(call: &Call) -> String {
    of_text(&writfold_harness::digest::canonical(call))
}

/// `sha256:` and the hex of `text`.
pub fn of_text(text: &str) -> String {
    let hash = Sha256::digest(text.as_bytes());
    let hex: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("sha256:{hex}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use writfold_harness::{
        id::{AgentId, CallId},
        tool::Kind,
    };

    fn call(args: &str) -> Call {
        Call {
            net: false,
            shows: Vec::new(),
            commit: None,
            id: CallId(7),
            agent: AgentId::MAIN,
            tool: "run".into(),
            kind: Kind::Shell,
            subject: "gh pr create".into(),
            args: args.into(),
        }
    }

    #[test]
    fn the_same_bytes_give_the_same_digest_and_a_changed_argument_changes_it() {
        let base = of(&call(r#"{"outside":true,"why":"login"}"#));
        assert_eq!(base, of(&call(r#"{"outside":true,"why":"login"}"#)));
        assert_ne!(base, of(&call(r#"{"outside":true,"why":"logins"}"#)));
        assert_ne!(base, of(&call(r#"{"network":true,"why":"login"}"#)));
        assert!(base.starts_with("sha256:") && base.len() == "sha256:".len() + 64);
    }

    #[test]
    fn the_id_is_not_part_of_what_is_approved() {
        let mut other = call("{}");
        other.id = CallId(8);
        assert_eq!(of(&call("{}")), of(&other));
    }

    #[test]
    fn the_hash_is_sha256() {
        let empty = Sha256::digest(b"");
        let hex: String = empty.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(
            hex,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}

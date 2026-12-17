//! Closed tool declarations (#146). A definition binds the compiled grammar,
//! not a downloaded schema, a particular build or an observation of a call.
use writfold_sources::read_contract::PROFILE;

/// Only `repo.read` can opt in. Absence is a name-only grant.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Contract {
    Read,
}

impl Contract {
    pub const TOOL: &str = "repo.read";
    pub const NAME: &str = "repo.read/1";
    pub const VALIDATOR: &str = "read-json/1";
    pub const ADAPTER: &str = "git-path/1";
    pub const EFFECT: &str = "read:pinned-blob";

    /// Semantic tool identity, distinct from the raw TOML revision pinned
    /// in `invocation.definitions` for provenance.
    pub fn digest(self) -> String {
        match self {
            Self::Read => definition(Self::TOOL, Self::NAME, PROFILE),
        }
    }
}

fn definition(tool: &str, name: &str, profile: &[u8]) -> String {
    let mut bytes = Vec::new();
    for part in [tool.as_bytes(), name.as_bytes(), profile] {
        bytes.extend_from_slice(&(part.len() as u64).to_be_bytes());
        bytes.extend_from_slice(part);
    }
    super::invocation::sha(&bytes)
}

#[cfg(test)]
mod tests {
    use super::{Contract, PROFILE, definition};

    #[test]
    fn every_part_of_the_definition_is_bound() -> Result<(), std::str::Utf8Error> {
        let profile = std::str::from_utf8(PROFILE)?;
        let id = Contract::Read.digest();
        for field in [
            Contract::NAME,
            Contract::VALIDATOR,
            Contract::ADAPTER,
            Contract::EFFECT,
            "resources=none",
            "path=relative-git",
            "limit=eof|lines|bytes",
            "131072",
        ] {
            let other = profile.replace(field, "other");
            assert_ne!(
                id,
                definition(Contract::TOOL, Contract::NAME, other.as_bytes()),
                "{field}"
            );
        }
        assert_ne!(id, definition("repo.write", Contract::NAME, PROFILE));
        assert_ne!(id, definition(Contract::TOOL, "repo.read/2", PROFILE));
        assert_ne!(definition("ab", "c", b"d"), definition("a", "bc", b"d"));
        Ok(())
    }
}

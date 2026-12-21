//! A stop rule's scope keys (#754, RFC 2026-12-19-stop-scope): whether it
//! has any, the digest a ledger line answers for, and the directory its
//! file lives in. The keys are those of a `pre-tool-use` rule; `agents`
//! keeps its meaning (whose stop) and is not one of them.
use super::rules::{Event, Rule};
use sha2::{Digest, Sha256};

impl Rule {
    /// Whether this is a stop rule with scope keys: one the turn's calls
    /// bring in. A stop rule without them judges every stop.
    pub fn scoped(&self) -> bool {
        self.event == Event::Stop
            && !(self.commands.is_empty()
                && self.words.is_empty()
                && self.tools.is_empty()
                && self.kinds.is_empty()
                && self.paths.is_empty()
                && self.repos.is_empty()
                && self.spawns.is_empty())
    }

    /// The SHA-256 of the scope keys in canonical form, the first 16 hex
    /// digits: a ledger line that answers for this rule names it, so a line
    /// written before the keys changed is a doubt.
    pub fn scope_digest(&self) -> String {
        let mut text = String::new();
        let mut key = |name: &str, items: Vec<String>| {
            text.push_str(name);
            text.push('=');
            text.push_str(&items.join("\u{1f}"));
            text.push('\n');
        };
        key(
            "commands",
            self.commands.iter().map(|c| c.join(" ")).collect(),
        );
        key("command_has", self.words.has.clone());
        key("command_lacks", self.words.lacks.clone());
        key("tools", self.tools.clone());
        key(
            "kinds",
            self.kinds.iter().map(|k| format!("{k:?}")).collect(),
        );
        key("paths", self.paths.clone());
        key("repos", self.repos.clone());
        key("spawns", self.spawns.clone());
        let hash = Sha256::digest(text.as_bytes());
        crate::index::hex(&hash).chars().take(16).collect()
    }

    /// The rule directory a repository's rule is read from
    /// (`<top>/.writfold/guards`), `None` for the KB root's, which is in
    /// view of every call. A flow row's file is beside the directory.
    pub fn home(&self) -> Option<String> {
        let path = std::path::Path::new(&self.path);
        if path.is_relative() {
            return None;
        }
        let dir = path.parent()?;
        let guards = match dir.file_name().and_then(|n| n.to_str()) {
            Some("flows") => dir.with_file_name("guards"),
            _ => dir.to_path_buf(),
        };
        Some(guards.display().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::super::rules;

    const BASE: &str = "schema = \"writfold-guard-rule/1\"\nid = \"r\"\nevent = \"stop\"\nrequire = [\"run.current\"]\naction = \"block\"\n";

    fn parse(extra: &str) -> Result<rules::Rule, String> {
        rules::parse(&format!("{BASE}{extra}"), "r", ".writfold/guards/r.toml")
            .map_err(|e| format!("does not parse: {e:?}"))
    }

    #[test]
    fn a_stop_rule_is_scoped_by_any_key_and_the_digest_follows_them() -> Result<(), String> {
        assert!(!parse("")?.scoped());
        assert!(parse("kinds = [\"write\"]\n")?.scoped());
        assert!(parse("repos = [\"api\"]\n")?.scoped());
        let (a, b) = (
            parse("kinds = [\"write\"]\n")?,
            parse("kinds = [\"write\"]\npaths = [\"src/**\"]\n")?,
        );
        assert_eq!(a.scope_digest().len(), 16);
        assert_ne!(a.scope_digest(), b.scope_digest());
        assert_eq!(
            a.scope_digest(),
            parse("kinds = [\"write\"]\n")?.scope_digest()
        );
        assert_eq!(a.home(), None);
        Ok(())
    }
}

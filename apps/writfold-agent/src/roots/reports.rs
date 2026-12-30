//! `[reports]` of the operator's harness file (#892).

/// The deny list beside the file, and another tracker for a fork.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Tracker {
    pub deny: Option<String>,
    pub to: Option<String>,
}

impl Tracker {
    pub(super) fn set_word(&mut self, key: &str, word: &str) -> Result<(), String> {
        if word.is_empty() || word.contains(['"', '\\', '\0']) {
            return Err(format!("`{key}` is a plain quoted string"));
        }
        match key {
            "deny" if !word.contains('/') && !word.starts_with('.') => {
                self.deny = Some(word.to_owned());
            }
            "deny" => return Err("`deny` names a file beside this one, with no folder".to_owned()),
            "to" if repository(word) => self.to = Some(word.to_owned()),
            "to" => return Err("`to` is a repository on github.com: \"owner/name\"".to_owned()),
            _ => return Err(format!("`{key}` is not a key of `[reports]`")),
        }
        Ok(())
    }
}

/// `owner/name`, of the characters GitHub gives a repository: it goes into
/// an address and into `gh`'s arguments.
fn repository(word: &str) -> bool {
    let part = |part: &str| {
        !part.is_empty()
            && !part.starts_with(['-', '.'])
            && part
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    (word.split_once('/')).is_some_and(|(owner, name)| part(owner) && part(name))
}

#[cfg(test)]
mod tests {
    use crate::roots::parse;

    #[test]
    fn the_table_is_read_and_a_word_that_is_no_file_or_repository_is_not() {
        let file = |body: &str| {
            parse(&format!(
                "schema = \"writfold-harness/1\"\n[reports]\n{body}"
            ))
        };
        let said = file("deny = \"report-deny.toml\"\nto = \"a-b/c.d\"").map(|d| d.reports);
        let (set, line) = said.ok().flatten().unwrap_or_default();
        assert_eq!(set.deny.as_deref(), Some("report-deny.toml"));
        assert_eq!((set.to.as_deref(), line), (Some("a-b/c.d"), 2));
        for wrong in [
            "deny = \"../x.toml\"",
            "deny = \"/etc/x\"",
            "to = \"one\"",
            "to = \"a/b/c\"",
            "to = \"-a/b\"",
            "to = \"a/b?x\"",
            "to = \"host:a/b\"",
            "other = \"x\"",
        ] {
            assert!(file(wrong).is_err(), "{wrong}");
        }
        // The header alone counts: a project's file may not hold it.
        let bare = file("").ok().and_then(|d| d.operators_only());
        assert_eq!(bare, Some(("`[reports]`", 2)));
    }
}

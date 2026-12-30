//! The owed list: one `<source> <locator>` key per line (#1620).
use std::collections::BTreeSet;

use crate::CodecError;
use crate::snapshot::is_kind_word;

/// One owed key: `(source, locator)`, compared byte for byte.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct Key {
    pub source: String,
    pub locator: String,
}

/// The list of keys a crawl gate owes.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct OwedList {
    pub keys: Vec<Key>,
}

impl OwedList {
    /// Parse an owed list (`<source> <locator>` per line). Refuses bad syntax,
    /// whitespace in either field, userinfo, non-canonical HTTP(S) URLs, and
    /// duplicate keys. Never echoes a credential.
    pub fn parse(text: &str) -> Result<Self, CodecError> {
        let mut keys = Vec::new();
        let mut seen = BTreeSet::new();
        for (idx, line) in text.lines().enumerate() {
            let num = idx + 1;
            if line.is_empty() {
                continue;
            }
            let (source, locator) = line.split_once(' ').ok_or_else(|| {
                CodecError::malformed(format!("owed line {num}: expected `<source> <locator>`"))
            })?;
            if source.is_empty()
                || locator.is_empty()
                || source.chars().any(|c| c.is_whitespace() || c.is_control())
                || locator.chars().any(|c| c.is_whitespace() || c.is_control())
            {
                return Err(CodecError::malformed(format!(
                    "owed line {num}: source and locator hold no whitespace or control characters"
                )));
            }
            if !is_kind_word(source) {
                return Err(CodecError::malformed(format!(
                    "owed line {num}: invalid source kind `{source}`"
                )));
            }
            if crate::url::has_userinfo(locator) {
                return Err(CodecError::malformed(format!(
                    "owed line {num}: a locator carries no credentials"
                )));
            }
            let is_http = locator
                .get(..7)
                .is_some_and(|p| p.eq_ignore_ascii_case("http://"))
                || locator
                    .get(..8)
                    .is_some_and(|p| p.eq_ignore_ascii_case("https://"));
            if source == "web" || is_http {
                let canon = crate::url::key(locator)
                    .map_err(|why| CodecError::malformed(format!("owed line {num}: {why}")))?;
                if canon != locator {
                    return Err(CodecError::malformed(format!(
                        "owed line {num}: URL locator must be in canonical form `{canon}`"
                    )));
                }
            }
            let key = Key {
                source: source.to_owned(),
                locator: locator.to_owned(),
            };
            if !seen.insert(key.clone()) {
                return Err(CodecError::malformed(format!(
                    "owed line {num}: duplicate owed key"
                )));
            }
            keys.push(key);
        }
        Ok(Self { keys })
    }

    /// Render the owed list as `<source> <locator>\n` lines.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = String::new();
        for k in &self.keys {
            out.push_str(&k.source);
            out.push(' ');
            out.push_str(&k.locator);
            out.push('\n');
        }
        out.into_bytes()
    }
}

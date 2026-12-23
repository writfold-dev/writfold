use super::find::{self, Hit};
use super::secret;
use std::collections::BTreeMap;

/// What this machine knows to be private, built by the caller from the KB's
/// index and Git. Redaction reads nothing itself.
#[derive(Clone, Default)]
pub struct Known {
    /// Record IDs and aliases, asset names and the run's name.
    pub records: Vec<String>,
    pub branches: Vec<String>,
    /// Remote names and remote URLs.
    pub remotes: Vec<String>,
    /// Git's user name and e-mail, and the login name.
    pub names: Vec<String>,
    /// The home folder.
    pub home: Option<String>,
    /// Values that are secrets on this machine: those of the environment's
    /// secret names and of the stored sign-in ([`super::secret_values`]).
    /// They are compared, and never stored or shown.
    pub secrets: Vec<String>,
}

impl std::fmt::Debug for Known {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Known")
            .field("records", &self.records)
            .field("branches", &self.branches)
            .field("remotes", &self.remotes)
            .field("names", &self.names)
            .field("home", &self.home)
            .field("secrets", &self.secrets.len())
            .finish()
    }
}

/// The redacted text and what was replaced, as kinds and counts. An
/// original is never part of it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Redaction {
    pub text: String,
    pub replaced: Vec<(&'static str, usize)>,
}

/// Redacts the fields of one draft, so that the same token has the same
/// placeholder in each of them.
pub struct Redactor<'k> {
    known: &'k Known,
    /// Each original seen, by its kind, with its placeholder.
    seen: BTreeMap<(&'static str, String), String>,
}

/// One rule: its name and the first thing it finds in a stretch of text
/// that holds no placeholder.
type Rule = (&'static str, fn(&str, &Known) -> Option<Hit>);

/// The rules, in the order they are tried.
const RULES: [Rule; 9] = [
    ("secret", secret::secret),
    ("url", find::url),
    ("path", find::path),
    ("known", find::known),
    ("email", find::email),
    ("address", find::address),
    ("uuid", find::uuid),
    ("host", find::host),
    ("opaque", find::opaque),
];

/// Placeholders that carry no number: one per kind is enough.
const BARE: [&str; 6] = ["secret", "remote", "name", "email", "ip", "id"];
/// Placeholders numbered by first appearance.
const NUMBERED: [&str; 4] = ["path", "record", "branch", "host"];

impl<'k> Redactor<'k> {
    #[must_use]
    pub fn new(known: &'k Known) -> Self {
        let seen = BTreeMap::new();
        Redactor { known, seen }
    }

    /// The text with everything a rule knows replaced. The rules are applied
    /// until none finds anything, so redacting twice gives what redacting
    /// once gives.
    pub fn text(&mut self, text: &str) -> String {
        let mut pieces = split(text);
        while let Some((at, hit)) = self.first(&pieces) {
            let mark = self.mark(&hit);
            let plain = pieces[at].0.clone();
            let before = plain[..hit.start].to_owned();
            let after = plain[hit.end..].to_owned();
            pieces.splice(at..=at, [(before, false), (mark, true), (after, false)]);
        }
        pieces.into_iter().map(|p| p.0).collect()
    }

    /// The first rule that finds anything, and where.
    fn first(&self, pieces: &[(String, bool)]) -> Option<(usize, Hit)> {
        RULES.iter().find_map(|(_, rule)| {
            (pieces.iter().enumerate())
                .filter(|(_, (_, mark))| !mark)
                .find_map(|(at, (plain, _))| rule(plain, self.known).map(|hit| (at, hit)))
        })
    }

    /// The placeholder of this original, the same each time.
    fn mark(&mut self, hit: &Hit) -> String {
        let key = (hit.kind, hit.original.to_lowercase());
        if let Some(mark) = self.seen.get(&key) {
            return mark.clone();
        }
        let n = 1 + self.seen.keys().filter(|k| k.0 == hit.kind).count();
        let ext = hit.ext.map(|e| format!(".{e}")).unwrap_or_default();
        let mark = if BARE.contains(&hit.kind) {
            format!("<{}>", hit.kind)
        } else {
            format!("<{}-{n}{ext}>", hit.kind)
        };
        self.seen.insert(key, mark.clone());
        mark
    }

    /// How many different originals of each kind were replaced; `home` is
    /// there when a path held the home folder.
    #[must_use]
    pub fn replaced(&self) -> Vec<(&'static str, usize)> {
        let mut counts = BTreeMap::new();
        for (kind, _) in self.seen.keys() {
            *counts.entry(*kind).or_insert(0) += 1;
        }
        let home = self.known.home.as_deref().filter(|h| h.len() > 1);
        if let Some(home) = home.map(str::to_lowercase)
            && self
                .seen
                .keys()
                .any(|k| k.0 == "path" && k.1.contains(&home))
        {
            counts.insert("home", 1);
        }
        counts.into_iter().collect()
    }
}

/// One text redacted by itself.
///
/// The filter knows shapes and names, not meanings: a plain word that is
/// private stays, and so do the inner words of an unquoted path with spaces.
/// A known name shorter than five characters is replaced only where it
/// stands alone. That is why a person reads a report before it is sent.
#[must_use]
pub fn redact(text: &str, known: &Known) -> Redaction {
    let mut redactor = Redactor::new(known);
    let text = redactor.text(text);
    let replaced = redactor.replaced();
    Redaction { text, replaced }
}

/// Whether a word holds something shaped like a key or a token.
#[must_use]
pub fn secret_shaped(word: &str) -> bool {
    secret::secret(word, &Known::default()).is_some()
}

/// The text as stretches, each a placeholder (`true`) or not.
fn split(text: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('<') {
        plain.push_str(&rest[..open]);
        rest = &rest[open..];
        match placeholder(rest) {
            Some(len) => {
                out.push((std::mem::take(&mut plain), false));
                out.push((rest[..len].to_owned(), true));
                rest = &rest[len..];
            }
            None => {
                plain.push('<');
                rest = &rest[1..];
            }
        }
    }
    plain.push_str(rest);
    out.push((plain, false));
    out
}

/// The length of the placeholder `text` starts with, if it starts with one.
/// The grammar is closed, so no other words pass through as one.
fn placeholder(text: &str) -> Option<usize> {
    let end = text.find('>')?;
    let inner = &text[1..end];
    let numbered = |kind: &&str| {
        let Some(rest) = inner.strip_prefix(*kind).and_then(|r| r.strip_prefix('-')) else {
            return false;
        };
        let (n, ext) = rest
            .split_once('.')
            .map_or((rest, None), |(n, e)| (n, Some(e)));
        !n.is_empty()
            && n.len() <= 4
            && n.bytes().all(|b| b.is_ascii_digit())
            && ext.is_none_or(|e| *kind == "path" && find::EXTENSIONS.contains(&e))
    };
    let is = BARE.contains(&inner) || NUMBERED.iter().any(numbered);
    is.then_some(end + 1)
}

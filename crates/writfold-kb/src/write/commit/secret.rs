//! Strict secret refusal before a committing KB writes and commits (#1824,
//! section 4 of `docs/rfcs/2026-12-26-many-writers-one-kb.md`).
//!
//! Kept separate from `report::secret` (which redacts broadly for reports):
//! here a false positive refuses a real KB write, so key names (`session`,
//! `token`) and generic base64 runs are never checked, token prefixes use
//! their real lengths and alphabets, and environment variables must end in
//! a secret suffix, never be Git identity, a number or a path, and be at
//! least 16 characters long.
use crate::error::{KbError, Result};
use crate::workspace::{SecretBypass, Workspace};
use crate::write::Op;
use std::path::{Path, PathBuf};

/// Minimum length for an exact-compared machine secret (#1824).
pub const MIN_MACHINE_LEN: usize = 16;

/// One secret found in bytes about to be published; carries only the place
/// and kind, never the matched value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Hit {
    pub path: String,
    pub line: usize,
    pub kind: &'static str,
}

#[derive(Clone, Copy)]
enum Tail {
    /// ASCII alphanumeric only (no hyphens or underscores).
    Alnum,
    /// ASCII alphanumeric or `_`.
    AlnumUnder,
    /// ASCII alphanumeric or `-`.
    AlnumDash,
    /// ASCII alphanumeric, `-`, or `_`.
    AlnumDashUnder,
    /// Exact 16-char uppercase alphanumeric (AWS access key IDs).
    UpperAlnumExact,
}

impl Tail {
    fn accepts(self, c: char) -> bool {
        match self {
            Self::Alnum => c.is_ascii_alphanumeric(),
            Self::AlnumUnder => c.is_ascii_alphanumeric() || c == '_',
            Self::AlnumDash => c.is_ascii_alphanumeric() || c == '-',
            Self::AlnumDashUnder => c.is_ascii_alphanumeric() || c == '-' || c == '_',
            Self::UpperAlnumExact => c.is_ascii_uppercase() || c.is_ascii_digit(),
        }
    }
}

/// One strict token pattern: prefix, minimum tail length, tail alphabet,
/// and human-readable kind name.
pub struct Pattern {
    pub prefix: &'static str,
    pub min_tail: usize,
    tail: Tail,
    pub kind: &'static str,
}

/// Strict token table for pre-commit refusal (#1824). Each entry requires
/// the real prefix, alphabet, and length of that token kind so slugs,
/// ticket IDs, digests and prose pass without false positives.
pub const PATTERNS: [Pattern; 24] = [
    Pattern {
        prefix: "sk-proj-",
        min_tail: 20,
        tail: Tail::AlnumDashUnder,
        kind: "an API key",
    },
    Pattern {
        prefix: "sk-ant-",
        min_tail: 20,
        tail: Tail::AlnumDashUnder,
        kind: "an API key",
    },
    Pattern {
        prefix: "sk-svcacct-",
        min_tail: 20,
        tail: Tail::AlnumDashUnder,
        kind: "an API key",
    },
    Pattern {
        prefix: "sk-",
        min_tail: 20,
        tail: Tail::Alnum,
        kind: "an API key",
    },
    Pattern {
        prefix: "sk_live_",
        min_tail: 24,
        tail: Tail::Alnum,
        kind: "a Stripe key",
    },
    Pattern {
        prefix: "rk_live_",
        min_tail: 24,
        tail: Tail::Alnum,
        kind: "a Stripe key",
    },
    Pattern {
        prefix: "ghp_",
        min_tail: 30,
        tail: Tail::Alnum,
        kind: "a GitHub token",
    },
    Pattern {
        prefix: "gho_",
        min_tail: 30,
        tail: Tail::Alnum,
        kind: "a GitHub token",
    },
    Pattern {
        prefix: "ghs_",
        min_tail: 30,
        tail: Tail::Alnum,
        kind: "a GitHub token",
    },
    Pattern {
        prefix: "ghr_",
        min_tail: 30,
        tail: Tail::Alnum,
        kind: "a GitHub token",
    },
    Pattern {
        prefix: "ghu_",
        min_tail: 30,
        tail: Tail::Alnum,
        kind: "a GitHub token",
    },
    Pattern {
        prefix: "github_pat_",
        min_tail: 22,
        tail: Tail::AlnumUnder,
        kind: "a GitHub token",
    },
    Pattern {
        prefix: "glpat-",
        min_tail: 20,
        tail: Tail::AlnumDashUnder,
        kind: "a GitLab token",
    },
    Pattern {
        prefix: "npm_",
        min_tail: 30,
        tail: Tail::Alnum,
        kind: "an npm token",
    },
    Pattern {
        prefix: "hf_",
        min_tail: 30,
        tail: Tail::Alnum,
        kind: "a Hugging Face token",
    },
    Pattern {
        prefix: "AIza",
        min_tail: 35,
        tail: Tail::AlnumDashUnder,
        kind: "a Google API key",
    },
    Pattern {
        prefix: "xoxb-",
        min_tail: 20,
        tail: Tail::AlnumDash,
        kind: "a Slack token",
    },
    Pattern {
        prefix: "xoxp-",
        min_tail: 20,
        tail: Tail::AlnumDash,
        kind: "a Slack token",
    },
    Pattern {
        prefix: "xoxa-",
        min_tail: 20,
        tail: Tail::AlnumDash,
        kind: "a Slack token",
    },
    Pattern {
        prefix: "xoxr-",
        min_tail: 20,
        tail: Tail::AlnumDash,
        kind: "a Slack token",
    },
    Pattern {
        prefix: "xapp-",
        min_tail: 20,
        tail: Tail::AlnumDash,
        kind: "a Slack token",
    },
    Pattern {
        prefix: "pypi-",
        min_tail: 20,
        tail: Tail::AlnumDashUnder,
        kind: "a PyPI token",
    },
    Pattern {
        prefix: "AKIA",
        min_tail: 16,
        tail: Tail::UpperAlnumExact,
        kind: "an AWS access key",
    },
    Pattern {
        prefix: "ASIA",
        min_tail: 16,
        tail: Tail::UpperAlnumExact,
        kind: "an AWS access key",
    },
];

/// Refuse `ops` before any write or commit starts when a secret is found,
/// unless the operator set it aside with `--allow-secret-shape`.
pub(super) fn guard(ws: &Workspace, ops: &[Op]) -> Result<()> {
    let machine = machine_secrets();
    let Some(hit) = check_ops(ops, &machine) else {
        return Ok(());
    };
    if ws.secret_bypass.holds() {
        ws.trace()
            .commits
            .push("secret shape allowed by operator (--allow-secret-shape)".to_owned());
        return Ok(());
    }
    let why = match ws.secret_bypass {
        SecretBypass::None => format!(
            "{} line {} looks like {}; nothing was written",
            hit.path, hit.line, hit.kind
        ),
        SecretBypass::Model => format!(
            "{} line {} looks like {}; --allow-secret-shape from a model sets nothing aside; \
             nothing was written",
            hit.path, hit.line, hit.kind
        ),
        SecretBypass::Unwitnessed => format!(
            "{} line {} looks like {}; --allow-secret-shape unwitnessed sets nothing aside; \
             nothing was written",
            hit.path, hit.line, hit.kind
        ),
        SecretBypass::OperatorTyped | SecretBypass::OperatorAnswer => unreachable!(),
    };
    Err(KbError::Secret(why))
}

/// Check every file payload in `ops` in order; return the first hit, if any.
pub fn check_ops(ops: &[Op], machine: &[String]) -> Option<Hit> {
    for op in ops {
        match op {
            Op::Create { path, bytes } | Op::Replace { path, bytes, .. } => {
                let text = String::from_utf8_lossy(bytes);
                if let Some(hit) = check_text(path, &text, machine) {
                    return Some(hit);
                }
            }
            Op::CreateDir { path, files } => {
                for (rel, bytes) in files {
                    if rel.ends_with('/') {
                        continue;
                    }
                    let full = format!("{path}/{rel}");
                    let text = String::from_utf8_lossy(bytes);
                    if let Some(hit) = check_text(&full, &text, machine) {
                        return Some(hit);
                    }
                }
            }
            Op::Check(_) | Op::AbsentPrefix { .. } => {}
        }
    }
    None
}

/// Check `text` (at logical `path`) with the strict finder (#1824):
/// (1) exact machine values, (2) private key blocks, (3) strict token
/// prefixes. Reusable by hooks and `kb sync`.
pub fn check_text(path: &str, text: &str, machine: &[String]) -> Option<Hit> {
    find_machine(text, machine)
        .or_else(|| find_private_key(text))
        .or_else(|| find_token(text))
        .map(|(offset, kind)| Hit {
            path: path.to_owned(),
            line: line_number(text, offset),
            kind,
        })
}

/// Machine secrets from the current environment and stored sign-in file.
pub fn machine_secrets() -> Vec<String> {
    let vars = std::env::vars_os()
        .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)));
    let auth = sign_in_path().and_then(|p| std::fs::read_to_string(p).ok());
    machine_secrets_from(vars, auth.as_deref())
}

/// Pure helper for [`machine_secrets`]: filters environment variables and
/// optional sign-in JSON according to the strict rules of #1824.
pub fn machine_secrets_from(
    vars: impl Iterator<Item = (String, String)>,
    auth_json: Option<&str>,
) -> Vec<String> {
    let mut values = Vec::new();
    for (name, value) in vars {
        if is_secret_env(&name) && is_secret_value(&value) {
            values.push(value);
        }
    }
    if let Some(text) = auth_json {
        collect_sign_in(text, &mut values);
    }
    values.sort_by_key(|v| std::cmp::Reverse(v.len()));
    values.dedup();
    values
}

fn sign_in_path() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|home| home.join(".config"))
        })?;
    Some(config.join("writfold").join("auth.json"))
}

fn is_secret_env(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    if upper.starts_with("GIT_AUTHOR_") || upper.starts_with("GIT_COMMITTER_") {
        return false;
    }
    const SUFFIXES: [&str; 4] = ["_TOKEN", "_SECRET", "_PASSWORD", "_API_KEY"];
    SUFFIXES.iter().any(|suffix| upper.ends_with(suffix))
}

fn is_secret_value(value: &str) -> bool {
    if value.chars().count() < MIN_MACHINE_LEN {
        return false;
    }
    if looks_like_number(value) || looks_like_path(value) {
        return false;
    }
    !Path::new(value).exists()
}

fn looks_like_number(value: &str) -> bool {
    let body = value.strip_prefix('-').unwrap_or(value);
    !body.is_empty()
        && body.chars().all(|c| c.is_ascii_digit() || c == '.')
        && body.chars().any(|c| c.is_ascii_digit())
}

fn looks_like_path(value: &str) -> bool {
    if value.starts_with('/')
        || value.starts_with("~/")
        || value.starts_with("./")
        || value.starts_with("../")
    {
        return true;
    }
    let bytes = value.as_bytes();
    matches!(
        (bytes.first(), bytes.get(1), bytes.get(2)),
        (Some(d), Some(b':'), Some(b'\\' | b'/')) if d.is_ascii_alphabetic()
    )
}

fn collect_sign_in(text: &str, out: &mut Vec<String>) {
    fn walk(value: &serde_json::Value, named: bool, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (name, inner) in map {
                    let lower = name.to_ascii_lowercase();
                    if matches!(
                        lower.as_str(),
                        "token_type" | "type" | "scope" | "expires_in" | "expires_at"
                    ) {
                        continue;
                    }
                    let secret_key = ["token", "key", "secret", "refresh", "access", "cookie"]
                        .iter()
                        .any(|word| lower.contains(word));
                    walk(inner, named || secret_key, out);
                }
            }
            serde_json::Value::Array(list) => {
                for item in list {
                    walk(item, named, out);
                }
            }
            serde_json::Value::String(s) if named && is_secret_value(s) => {
                out.push(s.clone());
            }
            _ => {}
        }
    }
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(text) {
        walk(&value, false, out);
    }
}

fn find_machine(text: &str, machine: &[String]) -> Option<(usize, &'static str)> {
    machine.iter().find_map(|value| {
        if value.chars().count() < MIN_MACHINE_LEN {
            return None;
        }
        let at = text.find(value.as_str())?;
        Some((at, "a secret from this machine"))
    })
}

fn find_private_key(text: &str) -> Option<(usize, &'static str)> {
    text.match_indices("-----BEGIN ").find_map(|(at, begin)| {
        let rest = text.get(at.saturating_add(begin.len())..)?;
        let line = rest.split('\n').next()?;
        let header = line.split_once("-----")?.0;
        header
            .contains("PRIVATE KEY")
            .then_some((at, "a private key"))
    })
}

fn find_token(text: &str) -> Option<(usize, &'static str)> {
    let mut best: Option<(usize, &'static str)> = None;
    for pat in &PATTERNS {
        for (at, _) in text.match_indices(pat.prefix) {
            if !preceding_boundary(text, at) {
                continue;
            }
            let Some(rest) = text.get(at.saturating_add(pat.prefix.len())..) else {
                continue;
            };
            if matches_tail(rest, pat) {
                let earlier = best.is_none_or(|(prev, _)| at < prev);
                if earlier {
                    best = Some((at, pat.kind));
                }
                break;
            }
        }
    }
    best
}

fn preceding_boundary(text: &str, at: usize) -> bool {
    match text.get(..at).and_then(|before| before.chars().next_back()) {
        None => true,
        Some(c) => !(c.is_ascii_alphanumeric() || c == '_'),
    }
}

fn matches_tail(rest: &str, pat: &Pattern) -> bool {
    let mut len = 0usize;
    let mut byte_end = 0usize;
    let mut has_digit = false;
    let mut has_upper = false;
    let mut has_lower = false;
    for c in rest.chars() {
        if !pat.tail.accepts(c) {
            break;
        }
        len = len.saturating_add(1);
        byte_end = byte_end.saturating_add(c.len_utf8());
        has_digit |= c.is_ascii_digit();
        has_upper |= c.is_ascii_uppercase();
        has_lower |= c.is_ascii_lowercase();
    }
    let after = rest.get(byte_end..).and_then(|s| s.chars().next());
    match pat.tail {
        Tail::UpperAlnumExact => {
            len == pat.min_tail
                && has_digit
                && after.is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '_'))
        }
        _ => {
            len >= pat.min_tail
                && (has_digit || (has_upper && has_lower))
                && !matches!((pat.tail, after), (Tail::Alnum, Some('-')))
        }
    }
}

fn line_number(text: &str, offset: usize) -> usize {
    let prefix = text.get(..offset).unwrap_or(text);
    prefix
        .bytes()
        .filter(|&b| b == b'\n')
        .count()
        .saturating_add(1)
}

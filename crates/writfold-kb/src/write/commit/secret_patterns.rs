//! Strict token pattern table for pre-commit secret refusal (#1824).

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

pub(super) fn find_token(text: &str) -> Option<(usize, &'static str)> {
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

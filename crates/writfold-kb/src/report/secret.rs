//! What is a secret: a value this machine knows, a private key block, a
//! token by its shape, or what stands where a secret is written.
use super::find::{Hit, hit, path_shaped, words};
use super::redact::Known;

/// The shortest value of the environment or the sign-in that is compared.
const SHORTEST: usize = 6;

/// How a key or a token starts, and how many characters follow at least.
const PREFIXES: [(&str, usize); 18] = [
    ("sk-", 6),
    ("sk_live_", 8),
    ("rk_live_", 8),
    ("ghp_", 6),
    ("gho_", 6),
    ("ghs_", 6),
    ("ghr_", 6),
    ("ghu_", 6),
    ("github_pat_", 10),
    ("glpat-", 10),
    ("npm_", 20),
    ("hf_", 20),
    ("AIza", 20),
    ("xoxa-", 6),
    ("xoxb-", 6),
    ("xoxp-", 6),
    ("xoxr-", 6),
    ("xapp-", 10),
];

/// Words after which the next word is a secret.
const SCHEMES: [&str; 3] = ["bearer", "basic", "token"];

/// Names whose value, after `:` or `=`, is a secret.
const KEYS: [&str; 12] = [
    "api-key",
    "api_key",
    "apikey",
    "password",
    "passwd",
    "secret",
    "token",
    "access_key",
    "private_key",
    "authorization",
    "cookie",
    "session",
];

/// The headers whose whole value is a secret.
const HEADERS: [&str; 2] = ["authorization", "cookie"];

/// The flags that take a secret.
const FLAGS: [&str; 6] = [
    "--password",
    "--passwd",
    "--token",
    "--secret",
    "--api-key",
    "--client-secret",
];

/// The values to compare from `name` and `value` pairs of an environment:
/// those whose name says secret.
#[must_use]
pub fn secret_values(vars: impl Iterator<Item = (String, String)>) -> Vec<String> {
    let secret = |name: &str| {
        let name = name.to_uppercase();
        [
            "TOKEN",
            "SECRET",
            "KEY",
            "PASSWORD",
            "PASSWD",
            "CREDENTIAL",
            "AUTH",
            "COOKIE",
        ]
        .iter()
        .any(|w| name.contains(w))
    };
    vars.filter(|(name, value)| secret(name) && value.chars().count() >= SHORTEST)
        .map(|(_, value)| value)
        // A socket or a key file is a path, and goes as one.
        .filter(|value| !std::path::Path::new(value).exists())
        .collect()
}

/// The values to compare from a stored sign-in: what stands under a name
/// that says token, key or secret, at any depth.
#[must_use]
pub fn sign_in_values(file: &str) -> Vec<String> {
    fn walk(value: &serde_json::Value, named: bool, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (name, value) in map {
                    let name = name.to_lowercase();
                    let says = ["token", "key", "secret", "refresh", "access", "cookie"];
                    walk(value, named || says.iter().any(|s| name.contains(s)), out);
                }
            }
            serde_json::Value::Array(list) => {
                list.iter().for_each(|v| walk(v, named, out));
            }
            serde_json::Value::String(s) if named && s.chars().count() >= SHORTEST => {
                out.push(s.clone());
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    if let Ok(value) = serde_json::from_str(file) {
        walk(&value, false, &mut out);
    }
    out
}

/// The first secret in a stretch of text.
pub(super) fn secret(text: &str, known: &Known) -> Option<Hit> {
    held(text, known)
        .or_else(|| key_block(text))
        .or_else(|| base64_run(text))
        .or_else(|| written(text))
}

/// A value this machine knows, the longest first.
fn held(text: &str, known: &Known) -> Option<Hit> {
    let mut values: Vec<&String> = (known.secrets.iter())
        .filter(|v| v.chars().count() >= SHORTEST)
        .collect();
    values.sort_by_key(|v| std::cmp::Reverse(v.len()));
    values.into_iter().find_map(|v| {
        let start = text.find(v.as_str())?;
        Some(hit(start, v, "secret"))
    })
}

/// A private key, from its first line to its last, or to the end of the text.
fn key_block(text: &str) -> Option<Hit> {
    let (start, header) = text
        .match_indices("-----BEGIN ")
        .find_map(|(start, begin)| {
            let rest = &text[start + begin.len()..];
            let header = rest.split_once("-----")?.0;
            header.contains("PRIVATE KEY").then_some((start, header))
        })?;
    let body = start + "-----BEGIN ".len() + header.len() + "-----".len();
    let end = text[body..].find("-----END ").and_then(|at| {
        let after = body + at + "-----END ".len();
        text[after..]
            .find("-----")
            .map(|d| after + d + "-----".len())
    });
    Some(hit(
        start,
        &text[start..end.unwrap_or(text.len())],
        "secret",
    ))
}

/// A long run of base64 with both cases, whole: a key with `/` and `+` in it
/// is not three paths.
fn base64_run(text: &str) -> Option<Hit> {
    let part = |c: char| !(c.is_ascii_alphanumeric() || c == '+' || c == '/');
    let mut at = 0;
    text.split_inclusive(part).find_map(|piece| {
        let start = at;
        at += piece.len();
        let run = piece.strip_suffix(part).unwrap_or(piece);
        // A dotted word is a file or a host.
        let dotted = |mut c: std::str::Chars<'_>| {
            c.next() == Some('.') && c.next().is_some_and(char::is_alphanumeric)
        };
        let before = text[..start].ends_with('.');
        let after = dotted(text[start + run.len()..].chars());
        let cased = run.chars().any(|c| c.is_ascii_uppercase())
            && run.chars().any(|c| c.is_ascii_lowercase());
        let random = run.len() == 40 || run.chars().any(|c| c.is_ascii_digit() || c == '+');
        let rooted = run.starts_with('/') && run.len() != 40;
        (run.len() >= 32 && cased && random && !rooted && !before && !after)
            .then(|| hit(start, run, "secret"))
    })
}

/// Whether `word` holds a token by its shape.
fn key_shaped(word: &str) -> bool {
    let token = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    // Where a token may start: not inside a word, so `disk-usage` is none.
    let starts = |at: usize| !word[..at].ends_with(|c: char| c.is_ascii_alphanumeric());
    let prefixed = PREFIXES
        .iter()
        .chain([("pypi-", 16)].iter())
        .any(|(p, min)| {
            word.match_indices(p).any(|(at, _)| {
                let tail = &word[at + p.len()..];
                starts(at) && tail.chars().take_while(|c| token(*c)).count() >= *min
            })
        });
    let amazon = ["AKIA", "ASIA"].iter().any(|p| {
        word.match_indices(p).any(|(at, _)| {
            let id = word[at..].chars();
            let upper = |c: &char| c.is_ascii_uppercase() || c.is_ascii_digit();
            starts(at) && id.take_while(upper).count() == 20
        })
    });
    prefixed || amazon || (word.starts_with("eyJ") && word.matches('.').count() == 2)
}

/// Whether what stands after `name` and `:` or `=` is a secret.
fn names_secret(name: &str) -> bool {
    let lower = name.to_lowercase();
    let shouted = name.chars().all(|c| !c.is_ascii_lowercase())
        && ["_KEY", "_PASS", "_PWD"].iter().any(|s| name.ends_with(s));
    shouted || KEYS.iter().any(|k| lower.ends_with(k))
}

/// The value starting at `at`: a header's or a quoted one is whole.
fn value<'t>(text: &'t str, at: usize, word: &'t str, header: bool) -> &'t str {
    let quote = text[..at]
        .chars()
        .next_back()
        .filter(|c| "\"'`".contains(*c));
    if quote.is_none() && !header {
        return word;
    }
    let ends = |c: char| c == '\n' || quote.map_or_else(|| "\"'`".contains(c), |q| c == q);
    text[at..].split(ends).next().unwrap_or(word).trim_end()
}

/// A token by its shape, or what stands where a secret is written.
fn written(text: &str) -> Option<Hit> {
    let mut before = "";
    for (at, w) in words(text) {
        // `key: value`, `"key": "value"` and `key=value`.
        let gap = text[..at].trim_end_matches([' ', '\t', '"', '\'', '`']);
        let assigned = (gap.ends_with(':') || gap.ends_with('=')) && names_secret(before);
        let lower = before.to_lowercase();
        let scheme = SCHEMES.contains(&w.to_lowercase().as_str());
        if assigned {
            let header = gap.ends_with(':') && HEADERS.iter().any(|h| lower.ends_with(h));
            if header || !scheme {
                return Some(hit(at, value(text, at, w, header), "secret"));
            }
        }
        let digits = w.chars().any(|c| c.is_ascii_digit());
        let schemed =
            SCHEMES.contains(&lower.as_str()) && w.len() >= 8 && (lower == "bearer" || digits);
        let flagged = FLAGS.contains(&before) && !w.starts_with('-');
        // `-p` is also a path or a package: a password mixes letters with
        // digits or signs.
        let short = before == "-p"
            && !path_shaped(w)
            && w.chars().any(char::is_alphabetic)
            && w.chars()
                .any(|c| !(c.is_alphabetic() || "-_./".contains(c)));
        if key_shaped(w) || schemed || flagged || short {
            return Some(hit(at, w, "secret"));
        }
        // `name:value` in one word.
        if let Some((name, given)) = w.split_once(':')
            && !given.is_empty()
            && !given.starts_with(':')
            && names_secret(name)
        {
            return Some(hit(at + name.len() + 1, given, "secret"));
        }
        before = w;
    }
    None
}

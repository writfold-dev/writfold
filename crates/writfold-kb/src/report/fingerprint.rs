use sha2::{Digest, Sha256};

/// The first 16 hex digits of the SHA-256 of `about`, `kind` and `got`, with
/// `got` in lower case, placeholders without their numbers, every run of
/// digits as `0` and every run of white space as one space. The title and
/// what was expected are left out: a model words them anew each time.
#[must_use]
pub fn fingerprint(about: &str, kind: &str, got: &str) -> String {
    let mut hash = Sha256::new();
    for part in [about, kind, &level(got)] {
        hash.update(part.as_bytes());
        hash.update([0]);
    }
    let digest = hash.finalize();
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// `got` without what differs from one sighting of a fault to the next.
fn level(got: &str) -> String {
    let mut out = String::new();
    let lower = got.to_lowercase();
    let words: Vec<String> = lower.split_whitespace().map(unnumbered).collect();
    let mut digits = false;
    for c in words.join(" ").chars() {
        if !c.is_ascii_digit() {
            out.push(c);
        } else if !digits {
            out.push('0');
        }
        digits = c.is_ascii_digit();
    }
    out
}

/// A word with the number taken off each placeholder in it: `<path-2.rs>`
/// is `<path.rs>`.
fn unnumbered(word: &str) -> String {
    let mut parts = word.split('<');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        out.push('<');
        let mark = ["path-", "record-", "branch-", "host-"]
            .into_iter()
            .find(|m| part.starts_with(m));
        match mark {
            Some(m) => {
                out.push_str(m.trim_end_matches('-'));
                out.push_str(part[m.len()..].trim_start_matches(|c: char| c.is_ascii_digit()));
            }
            None => out.push_str(part),
        }
    }
    out
}

//! `robots.txt` (RFC 9309), the part a fetcher needs: the group for this
//! crawler's product token, else `*`; `Allow` and `Disallow` rules with `*`
//! and a closing `$`; the longest matching rule decides and `Allow` wins a
//! tie; no matching rule allows. Whether a seed may go ahead is then
//! `writfold_core::crawl::robots`.

/// The product token the crawler announces and matches groups by.
pub const AGENT: &str = "writfold-crawl";

struct Rule<'a> {
    allow: bool,
    pattern: &'a str,
}

fn field(line: &str) -> Option<(String, &str)> {
    let line = line.split('#').next().unwrap_or_default().trim();
    let (name, value) = line.split_once(':')?;
    Some((name.trim().to_ascii_lowercase(), value.trim()))
}

/// The rules of the groups naming `agent`, else of those naming `*`.
fn rules<'a>(text: &'a str, agent: &str) -> Vec<Rule<'a>> {
    let (mut named, mut star): (Vec<Rule<'a>>, Vec<Rule<'a>>) = (Vec::new(), Vec::new());
    let (mut hit_named, mut hit_star, mut open) = (false, false, false);
    let mut any_named = false;
    for line in text.lines() {
        let Some((name, value)) = field(line) else {
            continue;
        };
        match name.as_str() {
            "user-agent" => {
                if !open {
                    (hit_named, hit_star) = (false, false);
                }
                open = true;
                hit_named |= value.eq_ignore_ascii_case(agent);
                hit_star |= value == "*";
                any_named |= hit_named;
            }
            "allow" | "disallow" => {
                open = false;
                let rule = Rule {
                    allow: name == "allow",
                    pattern: value,
                };
                match (hit_named, hit_star) {
                    (true, _) => named.push(rule),
                    (false, true) => star.push(rule),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    match any_named {
        true => named,
        false => star,
    }
}

/// Every pattern position reached from `states` by following `*` for free.
fn spread(pattern: &[u8], states: &mut [bool]) {
    for (i, byte) in pattern.iter().enumerate() {
        if *byte == b'*'
            && states.get(i).copied().unwrap_or(false)
            && let Some(next) = states.get_mut(i + 1)
        {
            *next = true;
        }
    }
}

/// Whether `pattern` (with `*` and a closing `$`) matches the start of `path`.
/// A set of positions is carried along the path, so a hostile pattern costs
/// no more than its length times the path's.
fn matches(pattern: &str, path: &str) -> bool {
    let (pattern, anchored) = match pattern.strip_suffix('$') {
        Some(p) => (p.as_bytes(), true),
        None => (pattern.as_bytes(), false),
    };
    let mut states = vec![false; pattern.len() + 1];
    if let Some(first) = states.first_mut() {
        *first = true;
    }
    spread(pattern, &mut states);
    for byte in path.bytes() {
        if !anchored && states.last().copied().unwrap_or(false) {
            return true;
        }
        let mut next = vec![false; pattern.len() + 1];
        for (i, want) in pattern.iter().enumerate() {
            if !states.get(i).copied().unwrap_or(false) {
                continue;
            }
            let to = match *want == b'*' {
                true => i,
                false if *want == byte => i + 1,
                false => continue,
            };
            if let Some(slot) = next.get_mut(to) {
                *slot = true;
            }
        }
        spread(pattern, &mut next);
        states = next;
    }
    states.last().copied().unwrap_or(false)
}

/// May `agent` fetch `path` (with its query) under this `robots.txt`.
pub fn allows(text: &str, agent: &str, path: &str) -> bool {
    let mut best: Option<(usize, bool)> = None;
    for rule in rules(text, agent) {
        if rule.pattern.is_empty() || !matches(rule.pattern, path) {
            continue;
        }
        let key = (rule.pattern.len(), rule.allow);
        if best.is_none_or(|b| key > b) {
            best = Some(key);
        }
    }
    best.is_none_or(|(_, allow)| allow)
}

#[cfg(test)]
mod tests;

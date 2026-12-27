//! The `match:` line a text tier's hit shows.
use super::tier_only;
use crate::emit::More;
use crate::index::search;
use crate::session::Session;

/// The first line of `path` for which `hit` holds, as a `match:` line.
pub(super) fn snippet(
    session: &Session<'_>,
    tier: &str,
    path: &str,
    hit: &dyn Fn(&str) -> bool,
) -> More {
    let text = session.text(path).unwrap_or_default();
    let found = text
        .lines()
        .enumerate()
        .find(|(_, line)| hit(line))
        .map(|(index, line)| (u32::try_from(index + 1).unwrap_or(1), line.trim()));
    match found {
        Some((line, shown)) => More {
            extra: Vec::new(),
            status: None,
            label: "match",
            text: format!("{tier} {}", shown.chars().take(100).collect::<String>()),
            path: Some(path.to_owned()),
            line: Some(line),
            flags: Vec::new(),
        },
        None => tier_only(tier),
    }
}

/// A text tier's `match:` line: the body line FTS5 marked, or else the
/// first line holding a query word (a hit on the ID or title alone).
pub(super) fn matched(
    session: &Session<'_>,
    tier: &str,
    path: &str,
    line: search::Marked,
    hit: &dyn Fn(&str) -> bool,
) -> More {
    match line {
        Some((line, text)) => More {
            label: "match",
            text: format!(
                "{tier} {}",
                text.trim().chars().take(100).collect::<String>()
            ),
            path: Some(path.to_owned()),
            line: Some(line),
            ..More::default()
        },
        None => snippet(session, tier, path, hit),
    }
}

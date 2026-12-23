//! Whole-row paging can hide a selected dispute notice. The reader counts
//! scan and detail gaps; account here only for *additional* page losses.
use super::{Answer, Page, Row, shown};
use std::borrow::Cow;
use writfold_core::conflict::{self, Notice};

pub(super) struct Delivery<'a> {
    pub counts: Cow<'a, [(&'static str, usize)]>,
    pub notes: Cow<'a, [String]>,
    pub partial: bool,
}

pub(super) fn account<'a>(answer: &'a Answer, page: &Page) -> Delivery<'a> {
    let mut delivery = Delivery {
        counts: Cow::Borrowed(&answer.counts),
        notes: Cow::Borrowed(&answer.notes),
        partial: false,
    };
    let mut hidden = Vec::new();
    let mut first = None;
    for (i, row) in answer.rows.iter().enumerate() {
        if (page.from..page.to).contains(&i) || row.disputes.is_empty() {
            continue;
        }
        first.get_or_insert(row);
        hidden.extend(row.disputes.iter().map(|&finding| Notice {
            finding,
            shown: false,
        }));
    }
    if !hidden.is_empty() {
        delivery.partial = conflict::report(&hidden, false).partial;
        let counts = delivery.counts.to_mut();
        if let Some((_, n)) = counts
            .iter_mut()
            .find(|(key, _)| *key == "conflict_omitted")
        {
            *n = n.saturating_add(hidden.len());
        } else {
            counts.push(("conflict_omitted", hidden.len()));
        }
    }
    let blocked = page
        .needs
        .and_then(|_| answer.rows.get(page.from))
        .filter(|row| row.more.iter().any(|m| m.label == "acceptance"));
    if let Some(row) = blocked.or(first) {
        let mut source = location(row);
        if let Some(other) = first.filter(|other| row.id != other.id) {
            source.push_str(&format!("; {}", location(other)));
        }
        delivery.notes.to_mut().push(format!(
            "not on this page: {source}; retry by exact ID with a larger --budget-tokens or inspect the source at this revision"
        ));
    }
    delivery
}

impl Delivery<'_> {
    /// A page that holds rows back says so in words, last among the notes:
    /// the trailer's `omitted=` alone was read as a whole list (#943).
    pub(super) fn cut(mut self, answer: &Answer, page: &Page, budget: usize) -> Self {
        let omitted = answer.rows.len().saturating_sub(page.to);
        if omitted == 0 {
            return self;
        }
        let rows = if omitted == 1 { "row" } else { "rows" };
        // No cursor when no row fits: only a larger budget gets further.
        let on = (page.cursor.as_ref())
            .map(|cursor| format!("continue with --cursor {cursor}, or "))
            .unwrap_or_default();
        self.notes.to_mut().push(format!(
            "{omitted} more {rows} not shown: {on}raise --budget-tokens ({budget} now)"
        ));
        self
    }
}

/// A source hint, never a clipped executable command. Untrusted IDs and
/// paths must not inject terminal lines or consume unbounded trailer space.
fn hint(value: &str) -> String {
    if value.len() > 512 {
        let prefix: String = value.chars().take(120).collect();
        format!("{}… (truncated)", shown(&prefix, false))
    } else {
        shown(value, false)
    }
}

fn location(row: &Row) -> String {
    let id = hint(&row.id);
    let path = hint(row.path.as_deref().unwrap_or("unknown"));
    let warning = row
        .more
        .iter()
        .find(|m| m.label == "conflict")
        .and_then(|m| m.path.as_deref())
        .map(|p| format!("; conflict @{}", hint(p)))
        .unwrap_or_default();
    format!("{id} @{path}{warning}")
}

#[cfg(test)]
mod tests;

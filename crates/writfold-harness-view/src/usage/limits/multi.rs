//! Multi-provider "What is left" blocks for `/usage` (#1126).
use super::{extras, provider, refusal};
use crate::cells::Room;
use crate::line::{Line, Tone};
use crate::usage::{
    About, MARGIN,
    asked::{Asked, Credits},
    windows::{Clock, Row, column, dim, table},
};

/// One signed-in provider's "What is left" block (#1126). The view knows no
/// provider by name; the host fills one entry per signed-in provider, with
/// the session's provider first.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ProviderLeft {
    pub name: String,
    pub sign_in: String,
    pub plan: Option<String>,
    /// Who stated the numbers and when (e.g. `as source answered · 13:58 (undocumented)`).
    pub source: Option<String>,
    /// Short form of `source` for narrow screens (60 columns).
    pub short_source: Option<String>,
    /// Stated windows, if any.
    pub windows: Vec<writfold_harness::event::Window>,
    /// Unix timestamp when `windows` were stated.
    pub at: u64,
    /// Additional limits shown at >= 80 columns.
    pub more: Vec<(String, writfold_harness::event::Window)>,
    /// Saved resets, if stated.
    pub saved: Option<crate::usage::asked::Saved>,
    /// Credits balance, if stated.
    pub credits: Option<Credits>,
    /// Optional note/warning line under the provider heading.
    pub note: Option<(Tone, String)>,
    /// Lines shown when `windows` is empty (e.g. one line with the provider's page).
    pub empty: Vec<(Tone, String)>,
    /// Optional refusal banner for this provider.
    pub refused: Option<(String, u64, String)>,
}

/// Render one multi-provider [`ProviderLeft`] block (#1126). At 60 columns
/// every block keeps its heading and its main/tightest windows; none is dropped.
pub(super) fn draw_provider_block(
    out: &mut Vec<Line>,
    block: &ProviderLeft,
    clock: Clock,
    screen: usize,
    room: Room,
) {
    if let Some((name, request, words)) = &block.refused {
        let temp = About {
            refused: Some((name.clone(), *request, words.clone())),
            ..About::default()
        };
        refusal(out, &temp, room);
    }
    let mut right = Vec::new();
    if let Some(src) = &block.source {
        right.push(crate::decide::escape(src));
    }
    if let Some(short_src) = &block.short_source {
        right.push(crate::decide::escape(short_src));
    }
    let plan = block.plan.as_deref().map(crate::decide::escape);
    out.push(provider(
        &crate::decide::escape(&block.name),
        plan.as_deref(),
        &crate::decide::escape(&block.sign_in),
        &right,
        room,
    ));
    if let Some((tone, note)) = &block.note {
        dim(out, MARGIN, *tone, &crate::decide::escape(note), room);
    }
    if block.windows.is_empty() {
        for (tone, line) in &block.empty {
            dim(out, MARGIN, *tone, line, room);
        }
        return;
    }
    let mut windows: Vec<_> = block.windows.iter().collect();
    windows.sort_by_key(|w| std::cmp::Reverse(w.length));
    let mut rows: Vec<Row> = windows
        .into_iter()
        .map(|w| Row::of(w, None, block.at, clock))
        .collect();
    let more = block.more.len();
    if screen >= 80 {
        rows.extend(
            block
                .more
                .iter()
                .map(|(name, w)| Row::of(w, Some(name), block.at, clock)),
        );
    }
    table(out, &rows, screen, room);
    if screen < 80 && more > 0 {
        let s = if more == 1 { "" } else { "s" };
        dim(
            out,
            MARGIN,
            Tone::Dim,
            &format!("{more} more limit{s} on a wider screen"),
            room,
        );
    }
    if block.saved.is_some() || block.credits.is_some() {
        let said = Asked {
            saved: block.saved.clone(),
            credits: block.credits.clone(),
            ..Asked::default()
        };
        extras(out, &said, column(&rows, room), clock, room);
    }
}

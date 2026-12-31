//! Paste card under cursor and in-place unfolded paste window (#1465).
//! Matches `docs/design/pastes.md` (`on`, `on60`, `unfolded`, `unfolded60`,
//! `short`, `short60`, `atname`). Every character passes through `inert::shown`
//! so no control or bidirectional character ever reaches a terminal (P10).
use crate::editor::{Block, Pastes};
use writfold_harness_view::cells::{Draw, Room, cells, fit_line};
use writfold_harness_view::inert;
use writfold_harness_view::line::{Line, Tone};
use writfold_harness_view::paste_view::{self, WordSpec};

mod card;
pub(crate) use card::card;

/// Terminal height below which cards collapse to 1 row and unfolded windows to 3 lines.
const SHORT_HEIGHT: usize = 14;
/// Unfolded window rows on a normal terminal.
const UNFOLDED_ROWS: usize = 9;
/// Unfolded window rows on a short terminal (< 14 rows).
const SHORT_UNFOLDED_ROWS: usize = 3;

/// Whether `slice` contains an `@name` token (for the `atname` card footer).
fn has_at_name(slice: &str) -> bool {
    slice.split_whitespace().any(|tok| {
        tok.strip_prefix('@').is_some_and(|rest| {
            rest.chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '.' || c == '/')
        })
    })
}

/// Render a single sanitized line with `Tone::Warn` for unseen characters,
/// truncating to `inner` cells with `…` (or ASCII `...`).
fn clipped_content(raw_line: &str, inner: usize, room: Room, scroll: usize) -> Vec<(Tone, String)> {
    let shown = inert::shown(raw_line, "    ", &[]);
    let mut runs: Vec<(Tone, String)> = Vec::new();
    let mut char_pos = 0_usize;
    let mut used = 0_usize;
    let mark_w = (room.measure)('…');
    let total_w = cells(&shown.text, room.measure);
    let scrolled = scroll > 0;
    let avail = inner;
    let mut truncated = false;
    for (byte_at, ch) in shown.text.char_indices() {
        let w = (room.measure)(ch);
        if char_pos < scroll {
            char_pos = char_pos.saturating_add(w);
            continue;
        }
        let is_warn = shown
            .named
            .iter()
            .any(|&(a, b)| a <= byte_at && byte_at < b);
        let tone = if is_warn { Tone::Warn } else { Tone::Plain };
        let remaining_after = total_w.saturating_sub(char_pos.saturating_add(w));
        let need_ellipsis = remaining_after > 0;
        if need_ellipsis && used.saturating_add(w).saturating_add(mark_w) > avail {
            truncated = true;
            break;
        }
        if used.saturating_add(w) > avail {
            truncated = true;
            break;
        }
        match runs.last_mut() {
            Some((t, buf)) if *t == tone => buf.push(ch),
            _ => runs.push((tone, ch.to_string())),
        }
        used = used.saturating_add(w);
        char_pos = char_pos.saturating_add(w);
    }
    let _ = scrolled;
    if truncated && avail >= mark_w {
        runs.push((Tone::Faint, "…".to_owned()));
    }
    runs
}

fn push_unfolded_head(
    rows: &mut Vec<Line>,
    before_raw: &str,
    token: &str,
    to: Option<&str>,
    gutter_w: usize,
    room: Room,
) {
    let before_shown = inert::shown(before_raw, "    ", &[]).text;
    let mut head = Line::new(Tone::Accent, "❯ ");
    if let Some(name) = to {
        head.push(Tone::Amber, &format!("To {name}"));
        head.push(Tone::Faint, " │ ");
    }
    let fits_one = !before_shown.contains('\n')
        && cells(&head.text, room.measure)
            .saturating_add(cells(&before_shown, room.measure))
            .saturating_add(cells(token, room.measure))
            <= room.width;
    if fits_one {
        head.push(Tone::Plain, &before_shown);
        head.push(Tone::TabWait, token);
        rows.push(fit_line(head, room));
        return;
    }
    if before_shown.is_empty() {
        head.push(Tone::TabWait, token);
        rows.push(fit_line(head, room));
        return;
    }
    head.push(Tone::Plain, before_shown.lines().next().unwrap_or_default());
    rows.push(fit_line(head, room));
    for extra in before_shown.lines().skip(1) {
        let mut l = Line::new(Tone::Plain, " ".repeat(gutter_w));
        l.push(Tone::Plain, extra);
        rows.push(fit_line(l, room));
    }
    let mut wline = Line::new(Tone::Plain, " ".repeat(gutter_w));
    wline.push(Tone::TabWait, token);
    rows.push(fit_line(wline, room));
}

#[expect(
    clippy::too_many_arguments,
    reason = "updates cursor position while rendering trailing lines after an unfolded paste"
)]
fn push_unfolded_tail(
    rows: &mut Vec<Line>,
    after_raw: &str,
    cursor: usize,
    block_to: usize,
    cur_in_block: bool,
    gutter_w: usize,
    room: Room,
    caret: &mut (usize, usize),
) {
    let after_trimmed = after_raw.strip_prefix(' ').unwrap_or(after_raw);
    if after_trimmed.is_empty() {
        return;
    }
    let after_shown = inert::shown(after_trimmed, "    ", &[]).text;
    for part in after_shown.split('\n') {
        let mut l = Line::new(Tone::Plain, " ".repeat(gutter_w));
        l.push(Tone::Plain, part);
        if !cur_in_block && cursor > block_to {
            let tail_rel = cursor.saturating_sub(block_to);
            let col = cells(
                &inert::shown(after_raw.get(..tail_rel).unwrap_or_default(), "    ", &[]).text,
                room.measure,
            );
            *caret = (
                rows.len(),
                gutter_w
                    .saturating_add(col)
                    .min(room.width.saturating_sub(1)),
            );
        }
        rows.push(fit_line(l, room));
    }
}

/// Render the scrolled window of lines for an unfolded paste and update `caret`
/// when `cursor` lies inside `block`.
#[expect(
    clippy::too_many_arguments,
    reason = "computes window bounds, line numbers, hscroll and caret for one unfolded block"
)]
fn push_unfolded_window(
    rows: &mut Vec<Line>,
    slice: &str,
    cursor: usize,
    block: Block,
    room: Room,
    ascii: bool,
    height: usize,
    caret: &mut (usize, usize),
) -> bool {
    let max_window = if height < SHORT_HEIGHT {
        SHORT_UNFOLDED_ROWS
    } else {
        UNFOLDED_ROWS
    };
    let raw_lines: Vec<&str> = slice
        .strip_suffix('\n')
        .unwrap_or(slice)
        .split('\n')
        .collect();
    let total = raw_lines.len().max(1);
    let cur_in_block = cursor >= block.from && cursor <= block.to;
    let rel_cursor = cursor.saturating_sub(block.from).min(slice.len());
    let before_cur = slice.get(..rel_cursor).unwrap_or_default();
    let cur_line = before_cur
        .matches('\n')
        .count()
        .min(total.saturating_sub(1));
    let cur_line_bytes = before_cur.rsplit('\n').next().unwrap_or_default();
    let cur_col_cells = cells(
        &inert::shown(cur_line_bytes, "    ", &[]).text,
        room.measure,
    );
    let (win_start, win_end) = window_range(total, cur_line, max_window);
    let bar = if ascii { "  | " } else { "  │ " };
    let num_w = total.to_string().len().max(3);
    let line_prefix_w = cells(bar, room.measure)
        .saturating_add(num_w)
        .saturating_add(2);
    let content_w = room.width.saturating_sub(line_prefix_w).max(1);
    let ellipsis = if ascii { "~" } else { "…" };
    if win_start > 0 {
        let row = Line::parts(&[
            (Tone::Faint, bar),
            (
                Tone::Dim,
                &format!("{:>num_w$}  {win_start} earlier lines", ellipsis),
            ),
        ]);
        rows.push(fit_line(row, room));
    }
    for idx in win_start..win_end {
        let text = raw_lines.get(idx).copied().unwrap_or_default();
        let is_cur = cur_in_block && idx == cur_line;
        let hscroll = if is_cur && cur_col_cells >= content_w {
            cur_col_cells.saturating_sub(content_w.saturating_sub(1))
        } else {
            0
        };
        let mut line = Line::parts(&[
            (Tone::Faint, bar),
            (Tone::Dim, &format!("{:>num_w$}  ", idx.saturating_add(1))),
        ]);
        for (tone, part) in clipped_content(text, content_w, room, hscroll) {
            line.push(tone, &part);
        }
        if is_cur {
            *caret = (
                rows.len(),
                line_prefix_w.saturating_add(cur_col_cells.saturating_sub(hscroll)),
            );
        }
        rows.push(fit_line(line, room));
    }
    let below = total.saturating_sub(win_end);
    if below > 0 {
        let row = Line::parts(&[
            (Tone::Faint, bar),
            (
                Tone::Dim,
                &format!("{:>num_w$}  {below} more lines", ellipsis),
            ),
        ]);
        rows.push(fit_line(row, room));
    }
    cur_in_block
}

/// Lay out a prompt that has an unfolded paste block in place (#1465).
/// Returns `(prompt_rows_between_rules, (cursor_row_in_prompt, cursor_col))`.
#[expect(
    clippy::too_many_arguments,
    reason = "renders prompt chrome around one unfolded paste window with cursor tracking"
)]
pub(crate) fn unfolded_prompt(
    draft: &str,
    cursor: usize,
    block: Block,
    _pastes: &Pastes,
    room: Room,
    fill: bool,
    height: usize,
    to: Option<&str>,
) -> (Vec<Line>, (usize, usize)) {
    let ascii = room.draw == Draw::Written;
    let rest_prefix = to.map_or_else(String::new, |name| format!("To {name} │ "));
    let gutter_w = 2_usize.saturating_add(cells(&rest_prefix, room.measure));
    let inner = room.width.saturating_sub(gutter_w).max(1);
    let before_raw = draft.get(..block.from).unwrap_or_default();
    let slice = draft.get(block.from..block.to).unwrap_or_default();
    let after_raw = draft.get(block.to..).unwrap_or_default();
    let spec = WordSpec {
        number: block.number,
        lines: block.lines,
        characters: block.characters,
        edited: block.edited,
        marked: block.marked(),
        on: false,
    };
    let token = paste_view::word(spec, room.width, inner, fill, room.measure);
    let mut rows: Vec<Line> = Vec::new();
    push_unfolded_head(&mut rows, before_raw, &token, to, gutter_w, room);
    let mut caret = (0_usize, gutter_w);
    let cur_in_block = push_unfolded_window(
        &mut rows, slice, cursor, block, room, ascii, height, &mut caret,
    );
    push_unfolded_tail(
        &mut rows,
        after_raw,
        cursor,
        block.to,
        cur_in_block,
        gutter_w,
        room,
        &mut caret,
    );
    if !cur_in_block && cursor < block.from {
        let col = cells(
            &inert::shown(draft.get(..cursor).unwrap_or_default(), "    ", &[]).text,
            room.measure,
        );
        caret = (
            0,
            gutter_w
                .saturating_add(col)
                .min(room.width.saturating_sub(1)),
        );
    }
    (rows, caret)
}

/// Compute `[start, end)` line range around `cur_line` so the unfolded window
/// (including any `earlier` / `more` summary rows) fits `max_rows`.
fn window_range(total: usize, cur_line: usize, max_rows: usize) -> (usize, usize) {
    if total <= max_rows {
        return (0, total);
    }
    let body_at_top = max_rows.saturating_sub(1).max(1);
    if cur_line < body_at_top {
        return (0, body_at_top.min(total));
    }
    let body_at_bottom = max_rows.saturating_sub(1).max(1);
    if cur_line >= total.saturating_sub(body_at_bottom) {
        return (total.saturating_sub(body_at_bottom), total);
    }
    let body_mid = max_rows.saturating_sub(2).max(1);
    let half = body_mid / 2;
    let start = cur_line.saturating_sub(half);
    let end = start.saturating_add(body_mid).min(total);
    (start, end)
}

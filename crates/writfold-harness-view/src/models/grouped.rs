//! Multi-provider grouped `/model` view (#1124): one group per signed-in
//! provider with its tightest remaining window at the right, inline effort
//! chooser (`←`/`→` with `[chosen]` on the focused row, range on unfocused
//! rows, `·` if none), capabilities, operator note, `children` mark, and
//! unsigned providers as one row at the end (`Enter` opens `/login`).
use super::{Efforts, Known, Models, ProviderGroup, WORD, tokens};
use crate::cells::{Room, cells, fit, fit_line};
use crate::line::{Fill, Line, Tone};
use crate::list::Row;
use crate::rank::{self, Source};
use writfold_harness::tool::picture::Takes;

/// Full name (`provider/id`) of `model`.
pub(super) fn full_id(model: &Known) -> String {
    if model.provider.is_empty() || model.id.starts_with(&format!("{}/", model.provider)) {
        model.id.clone()
    } else {
        format!("{}/{}", model.provider, model.id)
    }
}

/// Bare model id without its leading `provider/` prefix.
pub(super) fn bare_id(model: &Known) -> &str {
    if model.provider.is_empty() {
        return &model.id;
    }
    model
        .id
        .strip_prefix(&format!("{}/", model.provider))
        .unwrap_or(&model.id)
}

/// Whether `model` is the currently active session model.
fn is_used(models: &Models, model: &Known) -> bool {
    let full = full_id(model);
    let bare = bare_id(model);
    models.used.id == full || models.used.id == bare || models.used.id == model.id
}

/// Right-hand badge of a model row in grouped mode.
fn badge(models: &Models, model: &Known) -> &'static str {
    let full = full_id(model);
    let bare = bare_id(model);
    let in_list = |list: &[String]| {
        list.iter()
            .any(|one| one == &full || one == bare || one == &model.id)
    };
    if is_used(models, model) {
        "in use"
    } else if in_list(&models.removed) {
        "removed by the project"
    } else if in_list(&models.allowed) {
        "children"
    } else {
        ""
    }
}

/// Filterable rows for grouped `/model`: signed-in providers' models first
/// (in group order, filtered over `provider/id`), then unsigned providers as
/// `/login <id>` rows at the end.
pub(super) fn rows(models: &Models, rest: &str) -> Vec<Row> {
    let mut out = Vec::new();
    for group in models.groups.iter().filter(|g| g.signed_in) {
        let group_models: Vec<&Known> = models
            .all
            .iter()
            .filter(|m| m.provider == group.id)
            .collect();
        let matched: Vec<&Known> = if rest.is_empty() {
            group_models
        } else {
            let owned: Vec<(String, usize, &Known)> = group_models
                .iter()
                .enumerate()
                .map(|(order, m)| (full_id(m), order, *m))
                .collect();
            let items = owned
                .iter()
                .map(|(full, order, m)| ([full.as_str(), group.name.as_str()], *order, *m));
            rank::rank_fields(items, rest, Source::Models).0
        };
        for model in matched {
            let full = full_id(model);
            let bare = bare_id(model);
            out.push(Row {
                id: format!("{WORD}{full}"),
                label: bare.to_owned(),
                marks: rank::marks(bare, rest),
                middle: group.id.clone(),
                right: badge(models, model).to_owned(),
                off: None,
            });
        }
    }
    let query = rest.to_ascii_lowercase();
    for group in models.groups.iter().filter(|g| !g.signed_in) {
        let matches = query.is_empty()
            || group.id.to_ascii_lowercase().contains(&query)
            || group.name.to_ascii_lowercase().contains(&query);
        if matches {
            out.push(Row {
                id: format!("/login {}", group.id),
                label: group.name.clone(),
                marks: Vec::new(),
                middle: "not signed in".to_owned(),
                right: "enter opens /login".to_owned(),
                off: None,
            });
        }
    }
    out
}

/// Capabilities summary (`images · tools · cache`) for what `model` supports.
fn capabilities(model: &Known) -> String {
    let mut parts = Vec::new();
    if model.images == Takes::Yes {
        parts.push("images");
    }
    if model.tools {
        parts.push("tools");
    }
    if model.cache {
        parts.push("cache");
    }
    parts.join(" · ")
}

/// Compact effort range for an unfocused row (`low–max`, `high`, or `·`).
fn effort_range(efforts: Efforts) -> String {
    match efforts {
        Efforts::Unknown | Efforts::Takes([]) => "·".to_owned(),
        Efforts::Takes([only]) => (*only).to_owned(),
        Efforts::Takes([first, .., last]) => format!("{first}–{last}"),
    }
}

/// Right-align `right` onto `line` if it fits in `room.width`.
fn push_right(line: &mut Line, tone: Tone, right: &str, room: Room) {
    if right.is_empty() {
        return;
    }
    let used = cells(&line.text, room.measure);
    let need = cells(right, room.measure);
    let target = room.width.saturating_sub(2);
    if used.saturating_add(need).saturating_add(2) <= target {
        let gap = target.saturating_sub(used.saturating_add(need));
        line.push(Tone::Plain, &" ".repeat(gap));
        line.push(tone, right);
    }
}

/// Heading row for a signed-in provider group.
fn group_heading(group: &ProviderGroup, name_col: usize, room: Room) -> Line {
    let mut line = Line::new(Tone::Plain, "  ");
    line.push(Tone::Strong, &group.name);
    let left_text = group.left.as_deref().unwrap_or("left: not stated");
    let need = cells(left_text, room.measure);
    let target = room.width.saturating_sub(2);
    let pad = name_col
        .saturating_sub(cells(&group.name, room.measure))
        .saturating_add(2);
    let with_sign_in = cells(&line.text, room.measure)
        .saturating_add(pad)
        .saturating_add(cells(&group.sign_in, room.measure));
    if !group.sign_in.is_empty() && with_sign_in.saturating_add(need).saturating_add(2) <= target {
        line.push(Tone::Plain, &" ".repeat(pad));
        line.push(Tone::Dim, &group.sign_in);
    }
    let used = cells(&line.text, room.measure);
    if used.saturating_add(need).saturating_add(2) <= target {
        let gap = target.saturating_sub(used.saturating_add(need));
        line.push(Tone::Plain, &" ".repeat(gap));
        push_left_text(&mut line, left_text);
    }
    fit_line(line, room)
}

/// Paint `weekly 38% left` with `38% left` strong, or plain dim when not stated.
fn push_left_text(line: &mut Line, text: &str) {
    if let Some(pos) = text.find(|c: char| c.is_ascii_digit())
        && text.ends_with("left")
    {
        let (head, tail) = text.split_at(pos);
        line.push(Tone::Dim, head);
        line.push(Tone::Strong, tail);
    } else {
        line.push(Tone::Dim, text);
    }
}

/// Inline efforts for the focused row (`low  medium  [high]  xhigh  max`).
fn push_inline_efforts(line: &mut Line, words: &[&str], chosen: Option<usize>) {
    if words.is_empty() {
        line.push(Tone::Dim, "·");
        return;
    }
    for (idx, word) in words.iter().enumerate() {
        if idx > 0 {
            line.push(Tone::Plain, "  ");
        }
        if chosen == Some(idx) {
            line.push(Tone::Strong, &format!("[{word}]"));
        } else {
            line.push(Tone::Dim, word);
        }
    }
}

/// Column widths shared across all visible rows so columns stay aligned.
struct Layout {
    group_name: usize,
    id_col: usize,
    range_col: usize,
    show_ctx: bool,
    show_caps: bool,
    inline_efforts_on_second_line: bool,
}

impl Layout {
    fn compute(models: &Models, rows: &[Row], room: Room) -> Self {
        let group_name = models
            .groups
            .iter()
            .map(|g| cells(&g.name, room.measure))
            .max()
            .unwrap_or(10);
        let id_col = rows
            .iter()
            .filter(|r| r.id.starts_with(WORD))
            .map(|r| cells(&r.label, room.measure))
            .max()
            .unwrap_or(12)
            .min(24);
        let range_col = models
            .all
            .iter()
            .map(|m| cells(&effort_range(m.efforts), room.measure))
            .max()
            .unwrap_or(8)
            .max(10);
        Layout {
            group_name,
            id_col,
            range_col,
            show_ctx: room.width >= 80,
            show_caps: room.width >= 100,
            inline_efforts_on_second_line: room.width < 80,
        }
    }
}

fn push_unfocused_details(
    line: &mut Line,
    row: &Row,
    model: &Known,
    range: &str,
    layout: &Layout,
    room: Room,
) {
    let gap = layout
        .range_col
        .saturating_sub(cells(range, room.measure))
        .saturating_add(2);
    let mut details = capabilities(model);
    if let Some(note) = model.note.as_deref().filter(|n| !n.is_empty()) {
        if !details.is_empty() {
            details.push_str(" · ");
        }
        details.push_str(note);
    }
    if details.is_empty() {
        return;
    }
    line.push(Tone::Plain, &" ".repeat(gap));
    let right_reserve = if row.right.is_empty() {
        2
    } else {
        cells(&row.right, room.measure).saturating_add(4)
    };
    let avail = room
        .width
        .saturating_sub(cells(&line.text, room.measure))
        .saturating_sub(right_reserve);
    if avail >= 5 {
        let fitted = fit(
            &details,
            Room {
                width: avail,
                ..room
            },
        );
        line.push(Tone::Dim, &fitted);
    }
}

/// Draw one model row (plus a second focus-filled line at < 80 columns when
/// the focused model takes efforts).
fn draw_model_row(
    models: &Models,
    row: &Row,
    model: &Known,
    (focused, effort_at): (bool, Option<usize>),
    layout: &Layout,
    room: Room,
) -> Vec<Line> {
    let used = is_used(models, model);
    let mut line = Line::new(Tone::Accent, if focused { "▸ " } else { "  " });
    if used {
        line.push(Tone::Good, "● ");
    } else {
        line.push(Tone::Plain, "  ");
    }
    let id_text = fit(
        &row.label,
        Room {
            width: layout.id_col,
            ..room
        },
    );
    let id_tone = if focused { Tone::Strong } else { Tone::Plain };
    line.push(id_tone, &id_text);
    let pad = layout
        .id_col
        .saturating_sub(cells(&id_text, room.measure))
        .saturating_add(2);
    line.push(Tone::Plain, &" ".repeat(pad));

    if layout.show_ctx {
        let ctx = model.window.map_or_else(|| "·".to_owned(), tokens);
        line.push(Tone::Dim, &format!("{ctx:>5}  "));
    }

    let words = model.efforts.words();
    let mut second_line: Option<Line> = None;
    if focused {
        if layout.inline_efforts_on_second_line {
            if !words.is_empty() {
                let mut sub = Line::new(Tone::Plain, "    ");
                push_inline_efforts(&mut sub, words, effort_at);
                second_line = Some(fit_line(sub.filled(Fill::Focus), room));
            }
        } else {
            push_inline_efforts(&mut line, words, effort_at);
        }
    } else {
        let range = effort_range(model.efforts);
        line.push(Tone::Dim, &range);
        if layout.show_caps {
            push_unfocused_details(&mut line, row, model, &range, layout, room);
        }
    }

    push_right(&mut line, Tone::Dim, &row.right, room);
    if focused {
        line = line.filled(Fill::Focus);
    }
    let mut out = vec![fit_line(line, room)];
    if let Some(sub) = second_line {
        out.push(sub);
    }
    out
}

/// Draw an unsigned provider row (`/login <id>`).
fn draw_unsigned_row(row: &Row, focused: bool, name_col: usize, room: Room) -> Line {
    let mut line = Line::new(Tone::Accent, if focused { "▸ " } else { "  " });
    line.push(Tone::Strong, &row.label);
    let pad = name_col
        .saturating_sub(cells(&row.label, room.measure))
        .saturating_add(2);
    line.push(Tone::Plain, &" ".repeat(pad));
    line.push(Tone::Dim, &row.middle);
    push_right(&mut line, Tone::Dim, &row.right, room);
    if focused {
        line = line.filled(Fill::Focus);
    }
    fit_line(line, room)
}

/// Render the multi-provider grouped `/model` list.
pub fn draw(
    models: &Models,
    rows: &[Row],
    focus: Option<usize>,
    effort_at: Option<usize>,
    said: Option<&str>,
    room: Room,
) -> Vec<Line> {
    let layout = Layout::compute(models, rows, room);
    let header = if room.width >= 80 {
        "  models · enter uses it from the next request · esc closes"
    } else {
        "  models · enter uses it · esc closes"
    };
    let mut out = vec![fit_line(Line::new(Tone::Dim, header), room)];
    let mut last_group: Option<&str> = None;

    for (idx, row) in rows.iter().enumerate() {
        let focused = focus == Some(idx);
        if let Some(full) = row.id.strip_prefix(WORD) {
            let group_id = row.middle.as_str();
            if last_group != Some(group_id) {
                if let Some(group) = models.groups.iter().find(|g| g.id == group_id) {
                    out.push(group_heading(group, layout.group_name, room));
                }
                last_group = Some(group_id);
            }
            if let Some(model) = models.all.iter().find(|m| full_id(m) == full) {
                out.extend(draw_model_row(
                    models,
                    row,
                    model,
                    (focused, effort_at),
                    &layout,
                    room,
                ));
            }
        } else {
            last_group = None;
            out.push(draw_unsigned_row(row, focused, layout.group_name, room));
        }
    }

    if let Some(note) = said {
        out.push(fit_line(Line::new(Tone::Dim, format!("  {note}")), room));
    }
    out
}

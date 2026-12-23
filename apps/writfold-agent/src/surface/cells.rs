//! The prompt's rows, cut by cell and never by word.
use writfold_harness_view::layout::Measure;

/// Rows of `text` no wider than `width` cells, cut by character.
pub(super) fn hard_wrap(text: &str, width: usize, measure: Measure) -> Vec<String> {
    let width = width.max(1);
    let mut rows = vec![String::new()];
    let mut used = 0_usize;
    for letter in text.chars() {
        if letter == '\n' {
            rows.push(String::new());
            used = 0;
            continue;
        }
        let wide = measure(letter);
        if used.saturating_add(wide) > width && used > 0 {
            rows.push(String::new());
            used = 0;
        }
        if let Some(row) = rows.last_mut() {
            row.push(letter);
        }
        used = used.saturating_add(wide);
    }
    rows
}

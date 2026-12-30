//! Refused-text withholding notices and one-line payload formatting (#1598).
use crate::id::CallId;

/// `View::Injected` / `ItemsDropped` source tag for withheld text notices (#1598).
pub const WITHHELD_SOURCE: &str = "text:withheld";

/// One withheld item reported to the operator.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WithheldEntry {
    /// Human-readable item label (e.g. `read docs/big.txt`, `@notes.txt`, `note (steer)`).
    pub label: String,
    /// Original character count of the withheld text.
    pub chars: usize,
}

/// Summary emitted when one or more unaccepted text items are withheld after a
/// provider refusal (HTTP 400, 413, or 422).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TextWithheld {
    /// Provider HTTP status code (400, 413, or 422).
    pub status: u16,
    /// Scrubbed single-line provider reason.
    pub reason: String,
    /// Items withheld in conversation order.
    pub items: Vec<WithheldEntry>,
    /// Call IDs of withheld tool results and `@` attachments (for `saw:` / edit revocation).
    pub calls: Vec<CallId>,
    /// Whether the request is resent automatically once more without the withheld text.
    pub resent: bool,
}

/// Collapse line breaks so withheld notices and wire replacements stay one line.
pub fn one_line(reason: &str) -> String {
    let clean: String = reason
        .chars()
        .map(|ch| if matches!(ch, '\n' | '\r') { ' ' } else { ch })
        .collect();
    clean.trim().to_owned()
}

/// One-line wire replacement sent in place of withheld item text:
/// `[withheld: <reason>; <N> chars]`.
pub fn replacement_line(reason: &str, chars: usize) -> String {
    let why = one_line(reason);
    format!("[withheld: {why}; {chars} chars]")
}

/// Head and sub-rows of the operator's `◆` harness block for withheld text (#1598).
pub fn withheld_rows(notice: &TextWithheld) -> (String, Vec<String>) {
    let n = notice.items.len();
    let noun = if n == 1 { "item" } else { "items" };
    let pron = if n == 1 { "it" } else { "them" };
    let reason = one_line(&notice.reason);
    let head = format!("{n} {noun} withheld: {reason}");
    let mut rows: Vec<String> = notice
        .items
        .iter()
        .map(|entry| format!("{} \u{b7} {} chars", entry.label, entry.chars))
        .collect();
    if notice.resent {
        rows.push(format!("the request was sent once more without {pron}"));
    }
    (head, rows)
}

/// Format a [`TextWithheld`] notice as `head\nbody` for `View::Injected` / `ItemsDropped`.
pub fn withheld_payload(notice: &TextWithheld) -> String {
    let (head, rows) = withheld_rows(notice);
    if rows.is_empty() {
        head
    } else {
        format!("{head}\n{}", rows.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replacement_line_is_single_line_with_reason_and_char_count() {
        let line = replacement_line("the provider answered 400:\nbad text", 1234);
        assert!(!line.contains('\n') && !line.contains('\r'), "{line}");
        assert_eq!(
            line,
            "[withheld: the provider answered 400: bad text; 1234 chars]"
        );
    }

    #[test]
    fn withheld_rows_name_each_item_its_chars_and_resend() {
        let notice = TextWithheld {
            status: 413,
            reason: "the provider answered 413: payload too large".into(),
            items: vec![
                WithheldEntry {
                    label: "read big.log".into(),
                    chars: 90_000,
                },
                WithheldEntry {
                    label: "@note.txt".into(),
                    chars: 4_000,
                },
            ],
            calls: vec![CallId(1), CallId(2)],
            resent: true,
        };
        let (head, rows) = withheld_rows(&notice);
        assert_eq!(
            head,
            "2 items withheld: the provider answered 413: payload too large"
        );
        assert_eq!(
            rows,
            vec![
                "read big.log \u{b7} 90000 chars",
                "@note.txt \u{b7} 4000 chars",
                "the request was sent once more without them",
            ]
        );
    }
}

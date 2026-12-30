//! Picture metadata carried on tool outcomes and views (#1593, #1577).
//!
//! Never holds raw bytes: the session picture store holds the bytes on disk
//! under `<git-dir>/writfold/pictures/<session>/<sha256>`.
pub use writfold_core::native::picture::{Kind, Takes, Why};

/// `View::Injected` source tag for pictures taken out of a conversation (#1577).
pub const TAKEN_OUT_SOURCE: &str = "picture:taken_out";

/// `View::Injected` source tag for `@` attached path summaries (#1577).
pub const ATTACHED_SOURCE: &str = "picture:attached";

/// Format a `TakenOut` notice as `head\nbody` for `View::Injected` / `ItemsDropped`.
pub fn taken_out_payload(taken: &TakenOut) -> String {
    let (head, rows) = taken_out_rows(taken);
    if rows.is_empty() {
        head
    } else {
        format!("{head}\n{}", rows.join("\n"))
    }
}

/// Build the `head\nbody` payload for a prompt's `@` attached rows.
pub fn attached_payload(entries: &[AttachedRow]) -> String {
    let format_detail = |detail: &AttachedDetail| match detail {
        AttachedDetail::Picture { picture, record } => picture.summary_row(record.as_deref()),
        AttachedDetail::PathOnly(why) => format!("path only \u{b7} {why}"),
        AttachedDetail::Text(summary) => summary.clone(),
        AttachedDetail::NotAttached(why) => format!("\u{2717} not attached: {why}"),
    };
    let (head, rows) = if entries.len() == 1 {
        let one = &entries[0];
        (
            format!("Attached({})", one.path),
            vec![format_detail(&one.detail)],
        )
    } else {
        let ok = entries
            .iter()
            .filter(|e| {
                matches!(
                    e.detail,
                    AttachedDetail::Picture { .. } | AttachedDetail::Text(_)
                )
            })
            .count();
        let head = if ok == entries.len() {
            format!(
                "Attached({} paths) \u{b7} read when the prompt was sent",
                entries.len()
            )
        } else {
            format!(
                "Attached({ok} of {} paths) \u{b7} read when the prompt was sent",
                entries.len()
            )
        };
        let width = entries
            .iter()
            .map(|e| e.path.chars().count())
            .max()
            .unwrap_or(0)
            .saturating_add(4);
        let rows = entries
            .iter()
            .map(|e| {
                let pad = " ".repeat(width.saturating_sub(e.path.chars().count()));
                format!("{}{pad}{}", e.path, format_detail(&e.detail))
            })
            .collect();
        (head, rows)
    };
    if rows.is_empty() {
        head
    } else {
        format!("{head}\n{}", rows.join("\n"))
    }
}

/// Metadata of one picture returned by `read`. Never holds bytes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Picture {
    /// Lowercase 64-char hex SHA-256 of the stored bytes.
    pub digest: String,
    /// Kind from the file's leading bytes.
    pub kind: Kind,
    /// File size in bytes.
    pub bytes: u64,
    /// Pixel width from the header.
    pub width: u64,
    /// Pixel height from the header.
    pub height: u64,
    /// Path as named by the read (`docs/mock.png`).
    pub path: String,
}

/// One picture-left notice emitted when pictures are taken out of a
/// conversation (`◆` harness row, `docs/design/picture-input.md`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TakenOut {
    pub why: Why,
    /// Provider HTTP status code when `why == Why::Refused`.
    pub status: Option<u16>,
    /// Paths of the pictures taken out (empty for `Why::Room`).
    pub paths: Vec<String>,
    /// Number of pictures taken out.
    pub count: usize,
    /// Number of newest pictures kept (for `Why::Room`, always 4).
    pub kept: usize,
    /// Whether the request was sent once more without them (`again == true`).
    pub resent: bool,
}

/// One entry in a prompt's `◆ Attached(...)` summary block (`docs/design/picture-input.md`).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AttachedRow {
    pub path: String,
    pub detail: AttachedDetail,
}

/// What happened to one picked path attached to a prompt.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AttachedDetail {
    /// A picture was stored and attached.
    Picture {
        picture: Picture,
        record: Option<String>,
    },
    /// Non-text file attached as path only (`path only · ...`).
    PathOnly(String),
    /// Regular text file or folder listing (`complete · ...` or `partial · ...`).
    Text(String),
    /// Failed to attach (`✗ not attached: ...`).
    NotAttached(String),
}

impl Picture {
    /// First twelve hex characters of the SHA-256 digest.
    pub fn short_digest(&self) -> &str {
        short_digest(&self.digest)
    }

    /// Kind label as shown in transcript rows and result words.
    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            Kind::Png => "PNG",
            Kind::Other => "image",
        }
    }

    /// Transcript summary row:
    /// `picture · PNG 1280×800 · 212 KiB · sha256:3f9a2c41d07e · #4`
    pub fn summary_row(&self, record: Option<&str>) -> String {
        let mut parts = vec![
            "picture".to_owned(),
            format!("{} {}\u{00d7}{}", self.kind_name(), self.width, self.height),
            format_size(self.bytes),
            format!("sha256:{}", self.short_digest()),
        ];
        if let Some(rec) = record {
            parts.push(short_record(rec));
        }
        parts.join(" \u{b7} ")
    }
}

/// First twelve hex characters of `digest`, stripping an optional `sha256:` prefix.
pub fn short_digest(digest: &str) -> &str {
    let hex = digest.strip_prefix("sha256:").unwrap_or(digest);
    hex.get(..12).unwrap_or(hex)
}

/// Short ledger record number (`#4` from `ledger:s-1#4`), or `record` as-is.
pub fn short_record(record: &str) -> String {
    match record.rsplit_once('#') {
        Some((_, number)) if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) => {
            format!("#{number}")
        }
        _ => record.to_owned(),
    }
}

/// Format a byte count in `bytes`, `KiB`, or `MiB` (base 1,024; never `KB`/`MB`).
/// Never rounds down across a MiB limit so a file over 1 MiB never prints as `1 MiB`.
pub fn format_size(bytes: u64) -> String {
    const KIB: u64 = 1_024;
    const MIB: u64 = 1_048_576;
    if bytes < KIB {
        return format!("{bytes} bytes");
    }
    if bytes < MIB {
        return format!("{} KiB", bytes / KIB);
    }
    if bytes.is_multiple_of(MIB) {
        return format!("{} MiB", bytes / MIB);
    }
    let tenths = bytes.saturating_mul(10).div_ceil(MIB);
    let whole = tenths / 10;
    let rem = tenths % 10;
    format!("{whole}.{rem} MiB")
}

/// Words that stand in a picture's place inside a model request (`docs/rfcs/2026-12-26-pictures-as-content.md`).
///
/// Always says `taken out` (never `left`), and never says `next: read` after a
/// refusal by status.
pub fn words_for(why: Why, path: &str, status: Option<u16>) -> String {
    match why {
        Why::Model => "[picture not sent: this model takes no pictures]".to_owned(),
        Why::Summary => "[picture not sent with a summary's request]".to_owned(),
        Why::Refused => match status {
            Some(code) => format!(
                "[picture taken out: the provider refused the request that carried it ({code}); \
                 next: a smaller or different copy, written with a command]"
            ),
            None => "[picture taken out: the provider refused the request that carried it; \
                 next: a smaller or different copy, written with a command]"
                .to_owned(),
        },
        Why::Failed => {
            format!("[picture taken out: the request that carried it failed; next: read {path}]")
        }
        Why::Unknown => format!(
            "[picture taken out: the session stopped while a request carried it; next: read {path}]"
        ),
        Why::Room => {
            format!("[picture taken out for room: a request carries at most 8; next: read {path}]")
        }
        Why::Missing => {
            format!("[picture taken out: the session's copy of it is gone; next: read {path}]")
        }
    }
}

/// Format the head and sub-rows of a `◆` harness block when pictures are taken
/// out (`docs/design/picture-input.md`). Never says `next: read` or `left`.
pub fn taken_out_rows(taken: &TakenOut) -> (String, Vec<String>) {
    let n = taken.count;
    let noun = if n == 1 { "picture" } else { "pictures" };
    let pron = if n == 1 { "it" } else { "them" };
    let joined = taken.paths.join(" \u{b7} ");
    match taken.why {
        Why::Refused => {
            let code = taken.status.map(|c| format!(" ({c})")).unwrap_or_default();
            let head = format!(
                "{n} {noun} taken out: the provider refused the request that carried {pron}{code}"
            );
            let mut rows = Vec::new();
            if !joined.is_empty() {
                rows.push(joined);
            }
            if taken.resent {
                rows.push(format!("the request was sent once more without {pron}"));
            } else {
                rows.push(format!("the agent can read {pron} again"));
            }
            (head, rows)
        }
        Why::Failed => {
            let head = format!("{n} {noun} taken out: the request that carried {pron} failed");
            let row = if joined.is_empty() {
                format!("the agent can read {pron} again")
            } else {
                format!("{joined} \u{b7} the agent can read {pron} again")
            };
            (head, vec![row])
        }
        Why::Room => {
            let head = format!("{n} {noun} taken out for room: a request carries at most 8");
            let row = format!(
                "the {n} oldest; the {} newest stay \u{b7} the agent can read {pron} again",
                taken.kept
            );
            (head, vec![row])
        }
        Why::Unknown => {
            let head =
                format!("{n} {noun} taken out: the session stopped while a request carried {pron}");
            let row = if joined.is_empty() {
                format!("the agent can read {pron} again")
            } else {
                format!("{joined} \u{b7} the agent can read {pron} again")
            };
            (head, vec![row])
        }
        Why::Missing => {
            let head = format!("{n} {noun} taken out: the session's copy of {pron} is gone");
            let row = if joined.is_empty() {
                format!("the agent can read {pron} again")
            } else {
                format!("{joined} \u{b7} the agent can read {pron} again")
            };
            (head, vec![row])
        }
        Why::Model => (
            format!("{n} {noun} not sent: this model takes no pictures"),
            if joined.is_empty() {
                Vec::new()
            } else {
                vec![joined]
            },
        ),
        Why::Summary => (
            format!("{n} {noun} not sent with a summary's request"),
            if joined.is_empty() {
                Vec::new()
            } else {
                vec![joined]
            },
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_always_use_bytes_kib_or_mib() {
        assert_eq!(format_size(0), "0 bytes");
        assert_eq!(format_size(9), "9 bytes");
        assert_eq!(format_size(1_023), "1023 bytes");
        assert_eq!(format_size(1_024), "1 KiB");
        assert_eq!(format_size(212 * 1_024), "212 KiB");
        assert_eq!(format_size(1_048_576), "1 MiB");
        assert_eq!(format_size(5_452_595), "5.2 MiB");
        for sample in [0, 9, 1024, 217_088, 1_048_576, 5_452_595] {
            let text = format_size(sample);
            assert!(!text.contains("KB") && !text.contains("MB"), "{text}");
        }
    }

    #[test]
    fn words_say_taken_out_and_refused_never_says_next_read() {
        let refused = words_for(Why::Refused, "docs/mock.png", Some(400));
        assert!(refused.contains("taken out") && !refused.contains("left"));
        assert!(!refused.contains("next: read"), "{refused}");
        assert!(refused.contains("(400)"), "{refused}");

        let room = words_for(Why::Room, "docs/mock.png", None);
        assert_eq!(
            room,
            "[picture taken out for room: a request carries at most 8; next: read docs/mock.png]"
        );

        for why in [Why::Failed, Why::Unknown, Why::Missing] {
            let w = words_for(why, "docs/mock.png", None);
            assert!(w.contains("taken out") && !w.contains("left"), "{w}");
            assert!(w.contains("next: read docs/mock.png"), "{w}");
        }
    }
}

//! A picked file that is not text (#1048): its bytes are not sent, the
//! model gets what it is and how large, and the receipt claims nothing.
use writfold_harness::tool::{Coverage, Outcome, Receipt, Status, picture::format_size};

/// The first bytes of the picture formats people attach.
const PICTURES: [&[u8]; 3] = [b"\x89PNG\r\n", b"\xff\xd8\xff", b"GIF8"];

/// What is said of `bytes` when they are not text.
pub fn why(bytes: &[u8]) -> Option<String> {
    if std::str::from_utf8(bytes).is_ok() && !bytes.contains(&0) {
        return None;
    }
    let size = format_size(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
    let webp = bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP");
    let picture = webp || PICTURES.iter().any(|start| bytes.starts_with(start));
    Some(match picture {
        true => format!("an image, {size}: this model takes no pictures"),
        false => format!("not text, {size}"),
    })
}

/// The result of the call: it ran, and the model saw nothing of the file.
pub fn outcome(why: String) -> Outcome {
    Outcome {
        pictures: Vec::new(),
        did: Vec::new(),
        status: Status::Ok,
        text: format!("path only: {why}\n"),
        receipt: Receipt {
            record: None,
            source: None,
            coverage: Coverage::Unknown,
            lines: None,
        },
    }
}

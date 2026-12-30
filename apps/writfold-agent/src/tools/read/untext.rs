//! A picked file that is not text (#1048): its bytes are not sent, the
//! model gets what it is and how large, and the receipt claims nothing.
use writfold_harness::tool::{Coverage, Outcome, Receipt, Status};

/// The first bytes of the picture formats people attach.
const PICTURES: [&[u8]; 3] = [b"\x89PNG\r\n", b"\xff\xd8\xff", b"GIF8"];

/// What is said of `bytes` when they are not text.
pub fn why(bytes: &[u8]) -> Option<String> {
    if std::str::from_utf8(bytes).is_ok() && !bytes.contains(&0) {
        return None;
    }
    let size = size(bytes.len());
    let webp = bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP");
    let picture = webp || PICTURES.iter().any(|start| bytes.starts_with(start));
    Some(match picture {
        true => format!("an image, {size}: pictures are not sent to the model yet"),
        false => format!("not text, {size}"),
    })
}

fn size(bytes: usize) -> String {
    let over = |unit: usize| bytes.checked_div(unit).unwrap_or(0);
    match bytes {
        0..1024 => format!("{bytes} bytes"),
        1024..1_048_576 => format!("{} KiB", over(1024)),
        _ => {
            let tenths = over(104_857);
            let (whole, rest) = (tenths.checked_div(10), tenths.checked_rem(10));
            format!("{}.{} MiB", whole.unwrap_or(0), rest.unwrap_or(0))
        }
    }
}

/// The result of the call: it ran, and the model saw nothing of the file.
pub fn outcome(why: String) -> Outcome {
    Outcome {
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

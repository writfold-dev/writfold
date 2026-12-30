//! Unit tests for `inbox` (#1082), including the named test that fails if the
//! call to Core's proved `native::absent::takes` is removed.
use super::format::{self, MAX_LINE_BYTES, MAX_TEXT_BYTES, Record};
use super::sitting::admit_line;
use writfold_core::native::absent::{SkipWhy, Taken};

/// Removing the call to `writfold_core::native::absent::takes` in
/// `inbox::sitting::admit_line` fails this test (#1082 acceptance).
#[test]
fn removing_takes_call_fails_inbox_admission() {
    assert_eq!(admit_line(true, true, true, false), Taken::Take);
    assert_eq!(
        admit_line(false, false, false, true),
        Taken::Skip(SkipWhy::NotOwn)
    );
    assert_eq!(
        admit_line(false, true, false, true),
        Taken::Skip(SkipWhy::Outside)
    );
    assert_eq!(
        admit_line(false, true, true, true),
        Taken::Skip(SkipWhy::Seen)
    );
    assert_eq!(
        admit_line(false, true, true, false),
        Taken::Skip(SkipWhy::Unfit)
    );
}

#[test]
fn inbox_records_encode_with_leading_newline_and_respect_bounds() {
    let mail = Record::Mail {
        id: "m-1".to_owned(),
        to: "main".to_owned(),
        text: "hello".to_owned(),
    };
    let line = format::encode_line(&mail).unwrap_or_default();
    assert!(line.starts_with(b"\n") && line.ends_with(b"\n"));
    assert!(line.len() <= MAX_LINE_BYTES);
    let parsed = format::parse_raw(&line[1..line.len() - 1]);
    assert_eq!(parsed, Ok(mail));

    let too_long = Record::Mail {
        id: "m-big".to_owned(),
        to: "main".to_owned(),
        text: "a".repeat(MAX_TEXT_BYTES + 1),
    };
    let err = format::encode_line(&too_long).err().unwrap_or_default();
    assert!(err.contains("next:"), "{err}");

    let over_line = vec![b'x'; MAX_LINE_BYTES + 1];
    assert!(format::parse_raw(&over_line).is_err());
    assert!(format::parse_raw(&[0xff, 0xfe]).is_err());
    assert!(format::parse_raw(b"{not-json").is_err());
}

//! Path identity and canonical relationship file names (#1757,
//! `docs/rfcs/2026-12-26-record-format-and-layout.md`).
//!
//! A relationship file's name is `<type>__<from>__<to>.json` with parts
//! percent-escaped only for path-unsafe bytes, non-ASCII bytes, `%`, edge or
//! adjacent `_`, and a leading `.` on the first part. Every decision here is
//! pure, byte-level, and linked to `proofs/Calculus/Records.lean`.

use alloc::vec::Vec;

/// Whether byte `b` is always percent-escaped in a relationship name part.
pub fn is_escaped_char(b: u8) -> bool {
    matches!(
        b,
        b'/' | b'\\' | b':' | b'*' | b'?' | b'"' | b'<' | b'>' | b'|' | b'%'
    )
}

/// Whether byte `raw[i]` must be `%XX`-escaped in a part of a relationship name.
#[expect(
    clippy::manual_range_contains,
    reason = "direct integer bounds extract cleanly through Aeneas"
)]
pub fn needs_escape(raw: &[u8], i: usize, first_part: bool) -> bool {
    if i >= raw.len() {
        return false;
    }
    let b = raw[i];
    if b < 0x20 || b >= 0x7F || is_escaped_char(b) {
        return true;
    }
    if b == b'_' {
        if i == 0 || i + 1 == raw.len() {
            return true;
        }
        if i > 0 && raw[i - 1] == b'_' {
            return true;
        }
        return i + 1 < raw.len() && raw[i + 1] == b'_';
    }
    b == b'.' && first_part && i == 0
}

/// Uppercase hexadecimal ASCII byte for a 4-bit nibble `0..16`.
pub fn hex_upper(nibble: u8) -> u8 {
    if nibble < 10 {
        b'0' + nibble
    } else {
        b'A' + (nibble - 10)
    }
}

/// Decode one uppercase hexadecimal ASCII byte (`0-9`, `A-F` only).
#[expect(
    clippy::manual_range_contains,
    reason = "direct integer bounds extract cleanly through Aeneas"
)]
pub fn hex_val(b: u8) -> Option<u8> {
    if b >= b'0' && b <= b'9' {
        Some(b - b'0')
    } else if b >= b'A' && b <= b'F' {
        Some(b - b'A' + 10)
    } else {
        None
    }
}

/// Encode one part of a relationship file name.
pub fn encode_part(raw: &[u8], first_part: bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        let b = raw[i];
        if needs_escape(raw, i, first_part) {
            out.push(b'%');
            out.push(hex_upper(b / 16));
            out.push(hex_upper(b % 16));
        } else {
            out.push(b);
        }
        i += 1;
    }
    out
}

/// Decode one percent-escaped part of a relationship file name.
/// Lowercase hex digits and truncated escapes are refused.
pub fn decode_part(enc: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < enc.len() {
        let b = enc[i];
        if b == b'%' {
            if i + 2 >= enc.len() {
                return None;
            }
            let Some(hi) = hex_val(enc[i + 1]) else {
                return None;
            };
            let Some(lo) = hex_val(enc[i + 2]) else {
                return None;
            };
            out.push(hi * 16 + lo);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    Some(out)
}

/// Append all bytes of `src` to `out`.
pub fn push_bytes(mut out: Vec<u8>, src: &[u8]) -> Vec<u8> {
    let mut i = 0;
    while i < src.len() {
        out.push(src[i]);
        i += 1;
    }
    out
}

/// Canonical relationship file name `<type>__<from>__<to>.json`, or `None` when
/// any part is empty (`Calculus.Records.linkName`).
pub fn link_name(kind: &[u8], src: &[u8], dst: &[u8]) -> Option<Vec<u8>> {
    if kind.is_empty() || src.is_empty() || dst.is_empty() {
        return None;
    }
    let ek = encode_part(kind, true);
    let es = encode_part(src, false);
    let ed = encode_part(dst, false);
    let mut out = push_bytes(Vec::new(), &ek);
    out.push(b'_');
    out.push(b'_');
    out = push_bytes(out, &es);
    out.push(b'_');
    out.push(b'_');
    out = push_bytes(out, &ed);
    out.push(b'.');
    out.push(b'j');
    out.push(b's');
    out.push(b'o');
    out.push(b'n');
    Some(out)
}

/// Whether every byte in `raw` is 7-bit ASCII (`< 0x80`).
pub fn is_ascii(raw: &[u8]) -> bool {
    let mut i = 0;
    while i < raw.len() {
        if raw[i] >= 0x80 {
            return false;
        }
        i += 1;
    }
    true
}

/// Whether `name` ends with `.json`.
pub fn has_json_suffix(name: &[u8]) -> bool {
    if name.len() < 5 {
        return false;
    }
    let n = name.len();
    name[n - 5] == b'.'
        && name[n - 4] == b'j'
        && name[n - 3] == b's'
        && name[n - 2] == b'o'
        && name[n - 1] == b'n'
}

/// Find the first index `i >= from` with `i + 1 < limit` where `raw[i..i+2] == "__"`.
pub fn find_sep(raw: &[u8], from: usize, limit: usize) -> Option<usize> {
    let mut i = from;
    while i + 1 < limit && i + 1 < raw.len() {
        if raw[i] == b'_' && raw[i + 1] == b'_' {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Copy `raw[start..end]` into a fresh `Vec<u8>`.
pub fn slice_bytes(raw: &[u8], start: usize, end: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = start;
    while i < end && i < raw.len() {
        out.push(raw[i]);
        i += 1;
    }
    out
}

/// Exact byte-slice equality.
pub fn bytes_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// Parse a canonical relationship file name back into `(kind, src, dst)`,
/// refusing any non-canonical or malformed name (`Calculus.Records.names`).
pub fn names(name: &[u8]) -> Option<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    if !has_json_suffix(name) || !is_ascii(name) {
        return None;
    }
    let stem_len = name.len() - 5;
    let Some(p1) = find_sep(name, 0, stem_len) else {
        return None;
    };
    let Some(p2) = find_sep(name, p1 + 2, stem_len) else {
        return None;
    };
    if find_sep(name, p2 + 2, stem_len).is_some() {
        return None;
    }
    let s1 = slice_bytes(name, 0, p1);
    let s2 = slice_bytes(name, p1 + 2, p2);
    let s3 = slice_bytes(name, p2 + 2, stem_len);
    let Some(k) = decode_part(&s1) else {
        return None;
    };
    let Some(s) = decode_part(&s2) else {
        return None;
    };
    let Some(d) = decode_part(&s3) else {
        return None;
    };
    let Some(canon) = link_name(&k, &s, &d) else {
        return None;
    };
    if bytes_eq(&canon, name) {
        Some((k, s, d))
    } else {
        None
    }
}

/// Fold an ASCII uppercase letter `A..Z` to `a..z`.
#[expect(
    clippy::manual_range_contains,
    reason = "direct integer bounds extract cleanly through Aeneas"
)]
pub fn fold_byte(b: u8) -> u8 {
    if b >= b'A' && b <= b'Z' { b + 32 } else { b }
}

/// Fold ASCII uppercase letters in `raw` to lowercase (`Calculus.Records.foldAscii`).
pub fn fold_ascii(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        out.push(fold_byte(raw[i]));
        i += 1;
    }
    out
}

/// Whether `a` and `b` are equal after ASCII case folding.
pub fn same_folded(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if fold_byte(a[i]) != fold_byte(b[i]) {
            return false;
        }
        i += 1;
    }
    true
}

/// Lexicographic byte-order `<` (`Calculus.Records.bytesLt`).
pub fn bytes_lt(a: &[u8], b: &[u8]) -> bool {
    let mut i = 0;
    while i < a.len() && i < b.len() {
        if a[i] != b[i] {
            return a[i] < b[i];
        }
        i += 1;
    }
    a.len() < b.len()
}

/// Whether a file's content-stated ID agrees with the ID derived from its path
/// (`Calculus.Records.agrees`).
pub fn agrees(path_id: &[u8], content_id: &[u8]) -> bool {
    bytes_eq(path_id, content_id)
}

/// Whether a record file is valid: its path gives an ID, its content agrees with
/// that ID, and its path is the lowest holder (`Calculus.Records.validRecord`).
pub fn valid_record(path_has_id: bool, content_agrees: bool, is_holder: bool) -> bool {
    path_has_id && content_agrees && is_holder
}

/// Index of the lexicographically lowest path among `paths`, independent of parse
/// status (`Calculus.Records.holder`).
pub fn holder(paths: &[Vec<u8>]) -> Option<usize> {
    if paths.is_empty() {
        return None;
    }
    let mut best = 0;
    let mut i = 1;
    while i < paths.len() {
        if bytes_lt(&paths[i], &paths[best]) {
            best = i;
        }
        i += 1;
    }
    Some(best)
}

/// Whether `ids[i]` shares a case-folded key with a distinct later entry `ids[j]`.
pub fn has_case_partner(ids: &[Vec<u8>], i: usize) -> bool {
    let mut j = i + 1;
    while j < ids.len() {
        if !bytes_eq(&ids[i], &ids[j]) && same_folded(&ids[i], &ids[j]) {
            return true;
        }
        j += 1;
    }
    false
}

/// Whether any two distinct IDs in one family differ only in ASCII case
/// (`Calculus.Records.hasCaseDefect`).
pub fn has_case_defect(ids: &[Vec<u8>]) -> bool {
    let mut i = 0;
    while i < ids.len() {
        if has_case_partner(ids, i) {
            return true;
        }
        i += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_names_round_trip_and_refuse_malformed() {
        let cases = [
            (
                "depends-on",
                "harbor-api",
                "harbor-db",
                "depends-on__harbor-api__harbor-db.json",
            ),
            (
                "concerns",
                "HBR-101",
                "harbor-api",
                "concerns__HBR-101__harbor-api.json",
            ),
            (
                "concerns",
                "HBR-101",
                "inv:2026/x",
                "concerns__HBR-101__inv%3A2026%2Fx.json",
            ),
            (
                "infra/uses",
                "proposal/decision/keep_it",
                "a__b",
                "infra%2Fuses__proposal%2Fdecision%2Fkeep_it__a%5F%5Fb.json",
            ),
            (
                ".hidden",
                "_lead",
                "trail_",
                "%2Ehidden__%5Flead__trail%5F.json",
            ),
        ];
        for (k, s, d, want) in cases {
            let got = link_name(k.as_bytes(), s.as_bytes(), d.as_bytes());
            assert_eq!(got.as_deref(), Some(want.as_bytes()));
            let back = names(want.as_bytes());
            assert_eq!(
                back,
                Some((
                    k.as_bytes().to_vec(),
                    s.as_bytes().to_vec(),
                    d.as_bytes().to_vec()
                ))
            );
        }

        let refused = [
            "a__b.json",
            "a__b__c__d.json",
            "a__b__c.txt",
            "a__%2f__c.json",
            "a__b_%5F__c.json",
            "a__b/c__d.json",
            "a____c.json",
            "_a__b__c.json",
            "a__b__c_.json",
            "a__%61__c.json",
            "a__%48BR-101__c.json",
            "a__b:c__d.json",
            ".a__b__c.json",
        ];
        for bad in refused {
            assert_eq!(names(bad.as_bytes()), None, "{bad}");
        }
    }

    #[test]
    fn holder_and_case_defect_match_spec() {
        let paths = [b"ktlo/2026/z.md".to_vec(), b"ktlo/2025/a.md".to_vec()];
        assert_eq!(holder(&paths), Some(1));
        assert_eq!(holder(&[]), None);

        assert!(has_case_defect(
            &[b"HBR-101".to_vec(), b"hbr-101".to_vec(),]
        ));
        assert!(!has_case_defect(&[
            b"HBR-101".to_vec(),
            b"HBR-101".to_vec(),
            b"HBR-102".to_vec(),
        ]));
    }
}

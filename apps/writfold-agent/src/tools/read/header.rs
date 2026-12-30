//! Checked PNG header reader over untrusted leading bytes (#1592).
//!
//! Looks at the first 24 bytes and no more: checked access only, no
//! allocation, no decoder, no length taken on trust. Bounded Kani harnesses
//! cover every input the reader can be given (`scripts/bounded`).
use writfold_core::native::picture::Kind;

/// The 8-byte signature that starts every PNG file.
pub const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];

/// How many leading bytes the header reader inspects.
pub const HEADER_BYTES: usize = 24;

/// A file's kind from its leading bytes alone, never from its name.
/// Recognizes PNG by its full 8-byte signature; everything else is `Other`.
pub fn kind(prefix: &[u8]) -> Kind {
    match prefix.get(0..8) {
        Some(sig) if sig == PNG_SIGNATURE => Kind::Png,
        _ => Kind::Other,
    }
}

/// Width and height of a PNG from its first 24 bytes:
/// bytes `8..12` must be IHDR length 13 (`0x0000_000d`), bytes `12..16` must
/// be `IHDR`, and bytes `16..20` and `20..24` are big-endian `u32` width and
/// height, both at least 1. Zero or missing bytes return `None`.
pub fn png_size(prefix: &[u8]) -> Option<(u64, u64)> {
    let len = prefix.get(8..12)?;
    if len != [0, 0, 0, 13] {
        return None;
    }
    let tag = prefix.get(12..16)?;
    if tag != b"IHDR" {
        return None;
    }
    let w_bytes = prefix.get(16..20)?;
    let h_bytes = prefix.get(20..24)?;
    let width = u32::from_be_bytes([
        *w_bytes.first()?,
        *w_bytes.get(1)?,
        *w_bytes.get(2)?,
        *w_bytes.get(3)?,
    ]);
    let height = u32::from_be_bytes([
        *h_bytes.first()?,
        *h_bytes.get(1)?,
        *h_bytes.get(2)?,
        *h_bytes.get(3)?,
    ]);
    if width == 0 || height == 0 {
        return None;
    }
    Some((u64::from(width), u64::from(height)))
}

/// Whether `prefix` begins with a non-PNG image signature people attach
/// (JPEG, GIF, or WebP), so `read` can say `only PNG is sent`.
pub fn is_other_image(prefix: &[u8]) -> bool {
    let jpeg = prefix.get(0..3) == Some(b"\xff\xd8\xff".as_slice());
    let gif = prefix.get(0..4) == Some(b"GIF8".as_slice());
    let webp = prefix.get(0..4) == Some(b"RIFF".as_slice())
        && prefix.get(8..12) == Some(b"WEBP".as_slice());
    jpeg || gif || webp
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// Every input up to 12 bytes: no panic, `Kind::Png` iff bytes 0..8 are
    /// the full PNG signature.
    #[kani::proof]
    fn picture_kind_total() {
        let buf: [u8; 12] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= 12);
        let got = kind(&buf[..len]);
        let has_sig = len >= 8
            && buf[0] == 0x89
            && buf[1] == b'P'
            && buf[2] == b'N'
            && buf[3] == b'G'
            && buf[4] == b'\r'
            && buf[5] == b'\n'
            && buf[6] == 0x1a
            && buf[7] == b'\n';
        assert!((got == Kind::Png) == has_sig);
    }

    /// Every input up to 24 bytes: no panic; a size only from 24 bytes with
    /// length 13 at 8..12, `IHDR` at 12..16, and both sides at least 1.
    #[kani::proof]
    fn picture_png_size() {
        let buf: [u8; 24] = kani::any();
        let len: usize = kani::any();
        kani::assume(len <= 24);
        let got = png_size(&buf[..len]);
        if let Some((w, h)) = got {
            assert!(len == 24);
            assert!(buf[8] == 0 && buf[9] == 0 && buf[10] == 0 && buf[11] == 13);
            assert!(buf[12] == b'I' && buf[13] == b'H' && buf[14] == b'D' && buf[15] == b'R');
            assert!(w >= 1 && h >= 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png_header(w: u32, h: u32) -> [u8; 24] {
        let mut out = [0u8; 24];
        out[0..8].copy_from_slice(&PNG_SIGNATURE);
        out[8..12].copy_from_slice(&13u32.to_be_bytes());
        out[12..16].copy_from_slice(b"IHDR");
        out[16..20].copy_from_slice(&w.to_be_bytes());
        out[20..24].copy_from_slice(&h.to_be_bytes());
        out
    }

    #[test]
    fn recognizes_png_only_by_full_signature() {
        assert_eq!(kind(&PNG_SIGNATURE), Kind::Png);
        assert_eq!(kind(&png_header(1280, 800)), Kind::Png);
        for cut in 0..8 {
            assert_eq!(kind(&PNG_SIGNATURE[..cut]), Kind::Other);
        }
        assert_eq!(kind(b"\xff\xd8\xff\xe0rest"), Kind::Other);
        assert!(is_other_image(b"\xff\xd8\xff\xe0rest"));
        assert!(is_other_image(b"GIF89a"));
        assert!(is_other_image(b"RIFF\x00\x00\x00\x00WEBP"));
        assert!(!is_other_image(&PNG_SIGNATURE));
    }

    #[test]
    fn reads_valid_ihdr_and_rejects_short_zero_or_bad_chunks() {
        let valid = png_header(1280, 800);
        assert_eq!(png_size(&valid), Some((1280, 800)));
        for cut in 0..24 {
            assert_eq!(png_size(&valid[..cut]), None);
        }
        assert_eq!(png_size(&png_header(0, 800)), None);
        assert_eq!(png_size(&png_header(1280, 0)), None);
        let mut bad_tag = valid;
        bad_tag[12..16].copy_from_slice(b"IDAT");
        assert_eq!(png_size(&bad_tag), None);
        let mut bad_len = valid;
        bad_len[8..12].copy_from_slice(&14u32.to_be_bytes());
        assert_eq!(png_size(&bad_len), None);
    }
}

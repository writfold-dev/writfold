//! URL-safe base64 without padding (RFC 4648 section 5): the shape of a
//! PKCE challenge, a state and the parts of a JWT. Small enough to own, so
//! the credential path takes no new dependency.

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const STANDARD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with `=` padding (RFC 4648 section 4), used for inline
/// data URIs on the Responses wire (#1577).
pub fn encode_standard(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let word = chunk.iter().enumerate().fold(0u32, |acc, (at, byte)| {
            acc | (u32::from(*byte) << (16 - 8 * at))
        });
        for at in 0..=chunk.len() {
            let index = usize::try_from((word >> (18 - 6 * at)) & 63).unwrap_or(0);
            out.push(char::from(STANDARD.get(index).copied().unwrap_or(b'A')));
        }
        for _ in chunk.len()..3 {
            out.push('=');
        }
    }
    out
}

fn std_value(byte: u8) -> Option<u32> {
    let at = STANDARD.iter().position(|a| *a == byte)?;
    u32::try_from(at).ok()
}

/// Decode standard base64 (with or without `=` padding).
pub fn decode_standard(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=').as_bytes();
    if text.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    for chunk in text.chunks(4) {
        let mut word = 0u32;
        for (at, byte) in chunk.iter().enumerate() {
            word |= std_value(*byte)? << (18 - 6 * at);
        }
        for at in 0..chunk.len() - 1 {
            out.push(u8::try_from((word >> (16 - 8 * at)) & 255).ok()?);
        }
    }
    Some(out)
}

pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let word = chunk.iter().enumerate().fold(0u32, |acc, (at, byte)| {
            acc | (u32::from(*byte) << (16 - 8 * at))
        });
        for at in 0..=chunk.len() {
            let index = usize::try_from((word >> (18 - 6 * at)) & 63).unwrap_or(0);
            out.push(char::from(ALPHABET.get(index).copied().unwrap_or(b'A')));
        }
    }
    out
}

fn value(byte: u8) -> Option<u32> {
    let at = ALPHABET.iter().position(|a| *a == byte)?;
    u32::try_from(at).ok()
}

/// Decode, accepting a missing or present `=` padding; `None` for anything
/// that is not base64url.
pub fn decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=').as_bytes();
    if text.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    for chunk in text.chunks(4) {
        let mut word = 0u32;
        for (at, byte) in chunk.iter().enumerate() {
            word |= value(*byte)? << (18 - 6 * at);
        }
        for at in 0..chunk.len() - 1 {
            out.push(u8::try_from((word >> (16 - 8 * at)) & 255).ok()?);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_matches_the_rfc_vectors_and_round_trips_every_length() {
        assert_eq!(encode(b""), "");
        assert_eq!(encode(b"f"), "Zg");
        assert_eq!(encode(b"fo"), "Zm8");
        assert_eq!(encode(b"foo"), "Zm9v");
        assert_eq!(encode(&[0xfb, 0xff]), "-_8");
        for len in 0..40u8 {
            let bytes: Vec<u8> = (0..len).map(|n| n.wrapping_mul(37)).collect();
            assert_eq!(decode(&encode(&bytes)), Some(bytes));
        }
        assert_eq!(decode("Zg=="), Some(b"f".to_vec()));
        assert_eq!(decode("Z"), None);
        assert_eq!(decode("Zm 9"), None);
    }
}

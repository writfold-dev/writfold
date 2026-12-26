//! The id Git gives a blob, made here: the hash of `blob <len>\0<bytes>`
//! in the repository's object format. It is used for the text of a dirty
//! link, which is a few bytes and needs no filter, so that a tree of many
//! links starts no Git for each. A file's bytes still go to
//! `git hash-object`, which applies the repository's filters.
//!
//! SHA-1 is written out here (FIPS 180-4): it names an object and guards
//! nothing, and no crate of the workspace has it. It is tested against
//! the published vectors and, through the gate tests, against the ids Git
//! itself gives a committed link.
use sha2::{Digest as _, Sha256};

/// The id of the blob that holds `bytes`: SHA-256 where the repository's
/// ids are (`sha256`), else SHA-1.
pub(super) fn id(bytes: &[u8], sha256: bool) -> String {
    let mut object = format!("blob {}\0", bytes.len()).into_bytes();
    object.extend_from_slice(bytes);
    match sha256 {
        true => crate::index::hex(&Sha256::digest(&object)),
        false => crate::index::hex(&sha1(&object)),
    }
}

fn sha1(message: &[u8]) -> [u8; 20] {
    let mut state: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let bits = u64::try_from(message.len())
        .unwrap_or(u64::MAX)
        .wrapping_mul(8);
    let mut padded = message.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bits.to_be_bytes());
    for block in padded.as_chunks::<64>().0 {
        let mut w: Vec<u32> = (block.as_chunks::<4>().0.iter())
            .map(|word| u32::from_be_bytes(*word))
            .collect();
        for i in 16..80 {
            let word = w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16];
            w.push(word.rotate_left(1));
        }
        let [mut a, mut b, mut c, mut d, mut e] = state;
        for (i, word) in w.iter().enumerate() {
            let (f, k) = match i / 20 {
                0 => ((b & c) | (!b & d), 0x5A82_7999),
                1 => (b ^ c ^ d, 0x6ED9_EBA1),
                2 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6_u32),
            };
            let next = (a.rotate_left(5))
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            (e, d, c, b, a) = (d, c, b.rotate_left(30), a, next);
        }
        for (held, round) in state.iter_mut().zip([a, b, c, d, e]) {
            *held = held.wrapping_add(round);
        }
    }
    let mut out = [0; 20];
    for (four, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *four = word.to_be_bytes();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{id, sha1};
    use crate::index::hex;

    #[test]
    fn sha1_gives_the_published_digests() {
        // FIPS 180-4's examples, and lengths around a block's edge.
        assert_eq!(hex(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(
            hex(&sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert_eq!(
            hex(&sha1(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
        assert_eq!(
            hex(&sha1(&[b'a'; 1_000_000])),
            "34aa973cd4c4daa4f61eeb2bdbad27316534016f"
        );
        assert_eq!(
            hex(&sha1(&[b'a'; 55])),
            "c1c8bbdc22796e28c0e15163d20899b65621d65a"
        );
        assert_eq!(
            hex(&sha1(&[b'a'; 56])),
            "c2db330f6083854c99d4b5bfb6e8f29f201be699"
        );
        assert_eq!(
            hex(&sha1(&[b'a'; 64])),
            "0098ba824b5c16427bd7a1122a5a442a25ec644d"
        );
    }

    #[test]
    fn a_blobs_id_is_gits() {
        // `git hash-object --stdin < /dev/null`, and of `a.txt` with no
        // line end, in each object format.
        assert_eq!(id(b"", false), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
        assert_eq!(
            id(b"", true),
            "473a0f4c3be8a93681a267e3b1e9a7dcda1185436fe141f7749120a303721813"
        );
        assert_eq!(
            id(b"a.txt", false),
            "8d14cbf983b3fad683171c9418998d9f68340823"
        );
        assert_eq!(
            id(b"a.txt", true),
            "0efe919905516cae9a49c9b6d2728c6788da5c9133469312b2b5c053e78d1a6b"
        );
    }
}

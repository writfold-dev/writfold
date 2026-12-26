//! The id Git gives a blob, made here: the hash of `blob <len>\0<bytes>`
//! in the repository's object format. It is used for the text of a dirty
//! link, which is a few bytes and needs no filter, so that a tree of many
//! links starts no Git for each. A file's bytes still go to
//! `git hash-object`, which applies the repository's filters.
//!
//! The id is tested against Git's own, in both object formats, here and
//! through the gate tests (a committed link's id is the one made here).
use sha1::Sha1;
use sha2::{Digest as _, Sha256};

/// The id of the blob that holds `bytes`: SHA-256 where the repository's
/// ids are (`sha256`), else SHA-1.
pub(super) fn id(bytes: &[u8], sha256: bool) -> String {
    let mut object = format!("blob {}\0", bytes.len()).into_bytes();
    object.extend_from_slice(bytes);
    match sha256 {
        true => crate::index::hex(&Sha256::digest(&object)),
        false => crate::index::hex(&Sha1::digest(&object)),
    }
}

#[cfg(test)]
mod tests {
    use super::id;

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

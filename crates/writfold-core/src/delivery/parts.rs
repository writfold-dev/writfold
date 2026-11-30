//! A bundled candidate's parts against the bytes a call carries
//! (RFC 2026-11-27-outbound-remainder slice 2, #188, #242). Law U, said of
//! a bundle's parts: a part that differs is a witness, a part that could
//! not be read is left over, and no part is never a match. Translated and
//! proved (`proofs/Writfold/Delivery.lean`), linked to
//! `Calculus.universal`.

/// One routed part of a bundled candidate, against the bytes being posted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Part {
    /// The call carries the candidate's bytes for this part.
    Same,
    /// It carries other bytes.
    Differs,
    /// The call's bytes for this part could not be read.
    Unread,
    /// The route names a part the candidate does not have.
    NotInCandidate,
}

/// True exactly when there is at least one part and every part is `Same`.
pub fn parts_match(parts: &[Part]) -> bool {
    let mut index = 0;
    while index < parts.len() {
        if !matches!(parts[index], Part::Same) {
            return false;
        }
        index += 1;
    }
    index > 0
}

#[cfg(test)]
mod tests {
    use super::{Part, parts_match};

    #[test]
    fn every_part_must_be_the_same_and_there_must_be_one() {
        assert!(parts_match(&[Part::Same]));
        assert!(parts_match(&[Part::Same, Part::Same]));
        assert!(!parts_match(&[]));
        assert!(!parts_match(&[Part::Same, Part::Differs]));
        assert!(!parts_match(&[Part::Unread, Part::Same]));
        assert!(!parts_match(&[Part::NotInCandidate]));
    }
}

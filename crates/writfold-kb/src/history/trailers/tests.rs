use super::{Named, normal, read};
use crate::history::links::Links;

fn named(key: &str, reference: &str) -> Named {
    Named {
        key: key.into(),
        reference: reference.into(),
    }
}

#[test]
fn counted_trailers_name_references() {
    let l = Links::defaults();
    let m = "kb: a change (Refs #9)\n\nWhy it was made.\n\nRefs #31\n\nCo-Authored-By: A <a@b>\n";
    let said = read(&l, m);
    assert_eq!(said.named, vec![named("Refs", "#31")]);
    assert_eq!(said.unread, 0);
    let m = "s\n\nCloses: o/r#4, abc-12\nrefs: https://github.com/o/r/issues/7\nSigned-off-by: x\n";
    let said = read(&l, m);
    assert_eq!(
        said.named,
        vec![
            named("Closes", "o/r#4"),
            named("Closes", "ABC-12"),
            named("refs", "o/r#7")
        ]
    );
}

#[test]
fn what_is_not_a_counted_trailer_adds_nothing() {
    let l = Links::defaults();
    for m in [
        "Refs: #1",
        "subject\n\nFixes: #2\n",
        "subject\n\nCloses the gap between two readers.\n",
        "subject\n\nCloses #3 and more prose\n",
        "subject\n\nprose line\nRefs: #4\n",
        "subject\n\n  Refs: #5\n",
    ] {
        assert_eq!(read(&l, m).named, Vec::new(), "{m:?}");
        assert_eq!(read(&l, m).unread, 0, "{m:?}");
    }
}

#[test]
fn a_counted_trailer_naming_nothing_is_unread() {
    let l = Links::defaults();
    let said = read(&l, "s\n\nRefs: the design doc\nCloses: #8\n");
    assert_eq!(said.named, vec![named("Closes", "#8")]);
    assert_eq!(said.unread, 1);
    assert_eq!(read(&l, "s\n\nRefs:\n").unread, 1);
}

#[test]
fn normal_forms() {
    assert_eq!(normal("(#3)."), "#3");
    assert_eq!(normal("https://github.com/o/r/pull/12"), "o/r#12");
    assert_eq!(
        normal("https://github.com/o/r/blob/x"),
        "https://github.com/o/r/blob/x"
    );
    assert_eq!(normal("hbr-101"), "HBR-101");
    assert_eq!(normal("release-x"), "release-x");
}

/// A deterministic generator (xorshift64*).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        let n = u64::try_from(from.len()).unwrap_or(1).max(1);
        let i = usize::try_from(self.next() % n).unwrap_or(0);
        from.get(i).copied().unwrap_or("")
    }
}

const LINES: [&str; 14] = [
    "Refs #1",
    "Refs: #2, o/r#3",
    "Closes: ABC-4",
    "closes x",
    "Refs: prose",
    "Fixes: #5",
    "Co-Authored-By: A <a@b>",
    "Some prose line.",
    "Closes the gap",
    "",
    "Refs #6 then",
    "  indented: #7",
    "Key: https://github.com/o/r/issues/8",
    "\u{1f}\u{0}odd: bytes",
];

/// Properties over seeded random messages: every named reference is in a
/// form; the subject never counts; a trailer under a key that is not
/// counted, added to a block, changes nothing.
#[test]
fn properties_over_random_messages() {
    let l = Links::defaults();
    for seed in 1..=400u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
        let mut body = String::new();
        for _ in 0..(rng.next() % 9) {
            body.push_str(rng.pick(&LINES));
            body.push('\n');
        }
        let subject = rng.pick(&LINES);
        let message = format!("{subject}\n{body}");
        let said = read(&l, &message);
        for n in &said.named {
            assert!(l.is_reference(&n.reference), "{message:?}: {n:?}");
            assert!(l.counts(&n.key), "{message:?}: {n:?}");
        }
        assert_eq!(
            said,
            read(&l, &format!("Refs: #999\n{body}")),
            "{message:?}"
        );
        let extra = format!("{message}\n\nSigned-off-by: x\n");
        assert_eq!(said, read(&l, &extra), "{message:?}");
    }
}

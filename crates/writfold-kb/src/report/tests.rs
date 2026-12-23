use super::*;
use crate::deliver::config_check;

fn known() -> Known {
    let list = |all: &[&str]| all.iter().map(|s| (*s).to_owned()).collect();
    Known {
        records: list(&["OPS-4411", "billing-ledger", "zed"]),
        branches: list(&["feature/acme-refunds"]),
        remotes: list(&["upstream-acme", "git@git.acme.example:pay/ledger.git"]),
        names: list(&["Jo Quill", "jo@acme.example", "jquill"]),
        home: Some("/home/jquill".to_owned()),
    }
}

fn out(text: &str) -> String {
    redact(text, &known()).text
}

/// A rule, a text it alone takes, and what is left of it.
const SHAPES: &[(&str, &str, &str)] = &[
    ("secret", "key sk-proj-Ab12 here", "key <secret> here"),
    (
        "secret",
        "Authorization: Bearer abcdef123456",
        "Authorization: Bearer <secret>",
    ),
    ("secret", "x-api-key: hunter2hunter2", "x-api-key: <secret>"),
    ("secret", "password=hunter2 set", "password=<secret> set"),
    (
        "url",
        "see https://al:pw@ci.acme.com/x/y",
        "see https://<secret>@<host-1>/<path-1>",
    ),
    (
        "url",
        "clone git@github.com:acme/widget.git now",
        "clone <remote> now",
    ),
    (
        "url",
        "clone https://github.com/acme/widget.git",
        "clone https://<host-1>/<path-1>",
    ),
    (
        "url",
        "at http://localhost:8080/",
        "at http://localhost:8080/",
    ),
    (
        "path",
        "read src/billing/mod.rs:92 twice",
        "read <path-1.rs>:92 twice",
    ),
    (
        "path",
        "in /home/jquill/work/acme, then",
        "in <path-1>, then",
    ),
    ("path", r"in C:\Users\jo\acme.toml.", "in <path-1.toml>."),
    (
        "path",
        "open \"/srv/My Acme Stuff/a.txt\"",
        "open \"<path-1>\"",
    ),
    ("path", "edit acme-prices.yaml", "edit <path-1.yaml>"),
    (
        "known",
        "ticket ops-4411 is open",
        "ticket <record-1> is open",
    ),
    (
        "known",
        "on upstream-acme by jquill",
        "on <remote> by <name>",
    ),
    ("email", "mail a.b@other.example", "mail <email>"),
    (
        "address",
        "from 10.2.3.4:5432 and 127.0.0.1",
        "from <ip>:5432 and 127.0.0.1",
    ),
    (
        "address",
        "from fe80::1ff:fe23 and ::1",
        "from <ip> and ::1",
    ),
    (
        "uuid",
        "run abcdefab-cdef-abcd-efab-cdefabcdefab",
        "run <id>",
    ),
    (
        "host",
        "resolve db.prod.acme.internal first",
        "resolve <host-1> first",
    ),
    (
        "opaque",
        "commit 9f3c2a7b1d4e5f60a1b2 broke",
        "commit <id> broke",
    ),
];

/// Every rule has a shape here that only it takes: with the rule removed,
/// its row fails and names it.
#[test]
fn each_rule_takes_its_shape() {
    for (rule, text, want) in SHAPES {
        assert_eq!(out(text), *want, "rule {rule}: {text}");
    }
}

#[test]
fn receipts_and_plain_words_stay() {
    for text in [
        "records=3/3 and/or 14 rows · #40 at 14:02:11",
        "`complete · 14 rows`, v0.6.0-dev.85 on linux x86_64",
        "std::fs and self.id, e.g. unwrap_or_default",
        "the zedonk stays; a zebra too",
    ] {
        assert_eq!(out(text), text);
    }
}

#[test]
fn one_token_one_placeholder_and_counts_only() {
    let known = known();
    let mut redactor = Redactor::new(&known);
    let first = redactor.text("search in a/x.rs; edit b/y.rs");
    let second = redactor.text("again a/x.rs, OPS-4411 and ops-4411");
    assert_eq!(first, "search in <path-1.rs>; edit <path-2.rs>");
    assert_eq!(second, "again <path-1.rs>, <record-1> and <record-1>");
    assert_eq!(redactor.replaced(), [("path", 2), ("record", 1)]);
    let home = redact("cat /home/jquill/x.rs", &known).replaced;
    assert_eq!(home, [("home", 1), ("path", 1)]);
}

/// Words a generated text is made of.
const WORDS: [&str; 16] = [
    "the",
    "OPS-4411",
    "src/a.rs",
    "https://x.acme.com/p",
    "jo@acme.example",
    "10.1.2.3",
    "<path-1>",
    "<secret>",
    "<id>",
    "\"",
    ":",
    "=",
    "/",
    ".",
    "Bearer",
    "sk-abc123",
];

/// A text from a seed: words and known names, joined with or without space.
fn made(seed: u64, members: &[&str]) -> String {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut next = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % u64::try_from(n).unwrap_or(1)).unwrap_or(0)
    };
    let mut text = String::new();
    for _ in 0..next(9) + 1 {
        if next(3) == 0 {
            let member = members[next(members.len())];
            text += &match next(3) {
                0 => member.to_uppercase(),
                1 => member.to_lowercase(),
                _ => member.to_owned(),
            };
        } else {
            text += WORDS[next(WORDS.len())];
        }
        text += [" ", "", "/", "\"", "?x="][next(5)];
    }
    text
}

#[test]
fn redacting_twice_is_redacting_once_and_nothing_known_stays() {
    let members = [
        "OPS-4411",
        "billing-ledger",
        "feature/acme-refunds",
        "upstream-acme",
        "git@git.acme.example:pay/ledger.git",
        "Jo Quill",
        "jo@acme.example",
        "jquill",
    ];
    let known = known();
    for seed in 0..3000 {
        let text = made(seed, &members);
        let once = redact(&text, &known).text;
        assert_eq!(redact(&once, &known).text, once, "{text:?}");
        let lower = once.to_lowercase();
        for member in members {
            assert!(
                !lower.contains(&member.to_lowercase()),
                "{member}: {text:?} -> {once:?}"
            );
        }
    }
}

#[test]
fn the_fingerprint_is_the_fault_not_the_sighting() {
    let base = fingerprint("search", "bug", "9 rows under <path-1.rs>");
    assert_eq!(base.len(), 16);
    for same in [
        "9 rows under <path-7.rs>",
        "14   rows\nunder <path-2.rs>",
        "9 ROWS under <path-1.rs>",
    ] {
        assert_eq!(fingerprint("search", "bug", same), base, "{same}");
    }
    assert_ne!(fingerprint("run", "bug", "9 rows under <path-1.rs>"), base);
    assert_ne!(
        fingerprint("search", "docs", "9 rows under <path-1.rs>"),
        base
    );
    assert_ne!(
        fingerprint("search", "bug", "9 lines under <path-1.rs>"),
        base
    );
    assert_ne!(
        fingerprint("search", "bug", "9 rows under <path-1.md>"),
        base
    );
}

/// The tracker is searched for this value, so its recipe may not drift: the
/// bytes hashed are the three parts, each ended by a zero byte.
#[test]
fn the_recipe_is_pinned() {
    let got = "Rows  in <path-2.rs>: 14 of <record-3>";
    assert_eq!(fingerprint("search", "bug", got), "8353f0d321436e2a");
}

#[test]
fn a_deny_hit_names_line_column_and_rule_and_copies_nothing() {
    let list =
        "schema = \"writfold-deny/1\"\naudience = \"report\"\nrules = [\"codename: bluefin\"]\n";
    let deny = config_check::deny("report", "report-deny.toml", list);
    assert!(deny.is_ok());
    for deny in deny.into_iter() {
        let found = denied("one\nthe BlueFin job", &deny);
        let seen: Vec<_> = (found.iter())
            .map(|f| (f.line, f.rule.as_str(), f.detail.as_str()))
            .collect();
        assert_eq!(seen, [(2, "codename", "column 5")]);
    }
}

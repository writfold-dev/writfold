use super::*;
use crate::{
    cells::Room,
    declared::Def,
    list::{Key, Pick},
};

fn known(ids: &[&str]) -> Known {
    let def = |id: &&str| Def {
        id: (*id).to_owned(),
        file: format!(".writfold/skills/{id}.toml"),
        about: "5be1…c20a".to_owned(),
        ..Def::default()
    };
    let mut skills: Vec<Def> = ids.iter().map(def).collect();
    skills.push(Def {
        id: "broken".to_owned(),
        off: Some("its file does not parse: cannot be loaded".to_owned()),
        ..Def::default()
    });
    Known::of(Declared {
        skills,
        agents: Vec::new(),
    })
}

fn draft(text: &str) -> Draft<'_> {
    Draft {
        text,
        ..Draft::default()
    }
}

/// What acts, as it stands in the text, and the skills to load.
fn acts(draft: Draft<'_>) -> (Vec<&str>, Vec<String>) {
    let known = known(&["review", "re", "notes", "skill2", "status"]);
    let reads = super::acts(draft, &known);
    let marked = (reads.places().into_iter())
        .map(|(from, to)| draft.text.get(from..to).unwrap_or("not a place"))
        .collect();
    (marked, reads.ids())
}

#[test]
fn a_skill_is_named_anywhere_and_only_as_a_word() {
    for text in [
        "see /review",
        "/review the diff",
        "one\n/review",
        "(/review)",
        "is it \"/review\"?",
        "do /review, then go",
        "/review",
    ] {
        assert_eq!(
            acts(draft(text)),
            (vec!["/review"], vec!["review".into()]),
            "{text}"
        );
    }
    for text in [
        "a/review",
        "and/or 1/2",
        "/home/u/review",
        "https://x/review",
        "/review/x",
        "//review",
        "/reviews",
        "/nothing here",
        "see /broken",
        "a /model b",
        "",
    ] {
        assert_eq!(acts(draft(text)), (vec![], vec![]), "{text}");
    }
    let twice = acts(draft("/notes and /review and /notes"));
    assert_eq!(twice.0, ["/notes", "/review", "/notes"]);
    assert_eq!(twice.1, ["notes", "review"]);
    assert_eq!(acts(draft("/skill2 x")).1, ["skill2"]);
}

#[test]
fn a_command_is_one_at_the_start_and_takes_its_line() {
    for (text, word) in [
        ("/model", "/model"),
        ("  /kb find /review", "/kb"),
        ("/status", "/status"),
        ("/compact keep /notes", "/compact"),
        ("/exit", "/exit"),
    ] {
        assert_eq!(acts(draft(text)), (vec![word], vec![]), "{text}");
    }
    // Not sent, so nothing acts; `/re` alone is the command list's.
    for text in ["/help me /review", "/status now", "/nothing /review", "/re"] {
        assert_eq!(acts(draft(text)), (vec![], vec![]), "{text}");
    }
    assert_eq!(acts(draft("/re x")).1, ["re"]);
    assert_eq!(acts(draft("see /status")).1, ["status"]);
    let prompt = Draft {
        prompt: true,
        ..draft("/status and /review")
    };
    assert_eq!(acts(prompt).1, ["status", "review"]);
}

#[test]
fn a_pasted_word_is_text() {
    let text = "see /review and /notes";
    for pasted in [(0, 11), (5, 6), (10, 11)] {
        let pasted = [pasted];
        let draft = Draft {
            inert: &pasted,
            ..draft(text)
        };
        assert_eq!(acts(draft).1, ["notes"], "{pasted:?}");
    }
    // Straight after a folded paste, which is a word of its own.
    let ranges = [(0, 5)];
    let after = Draft {
        inert: &ranges,
        folds: &ranges,
        ..draft("a/b.c/review")
    };
    assert_eq!(acts(after).0, ["/review"]);
    assert_eq!(
        acts(Draft {
            folds: &[],
            ..after
        })
        .1,
        Vec::<String>::new()
    );
}

fn open(draft: Draft<'_>, at: usize, was: Option<Listing>, known: &Known) -> Option<Listing> {
    let found = super::listed(draft, at, known)?;
    Listing::open(found, draft.letters(found.0), was, known)
}

fn listed(text: &str, at: usize) -> Option<Listing> {
    let known = known(&["review", "deep-review", "notes"]);
    open(draft(text), at, None, &known)
}

fn drawn(list: &Listing, width: usize) -> Vec<String> {
    let known = known(&["review", "deep-review", "notes"]);
    let room = Room {
        width,
        measure: |_| 1,
        draw: crate::cells::Draw::Marks,
    };
    let loaded = BTreeSet::from(["notes".to_owned()]);
    (list.lines(&known.declared, &loaded, room).into_iter())
        .map(|line| line.text.trim_end().to_owned())
        .collect()
}

#[test]
fn the_list_opens_for_a_word_that_could_name_a_skill() {
    for (text, at) in [
        ("see /", 5),
        ("x\n/re", 5),
        ("see /re now", 7),
        ("/revi the diff", 5),
    ] {
        assert!(listed(text, at).is_some(), "{text}");
    }
    for (text, at) in [
        ("a/re", 4),
        ("/home/re", 8),
        ("see /home/re", 12),
        ("http://re", 9),
        ("/re", 3),
        ("/kb find /re", 12),
        ("see /zz", 7),
        ("see /re now", 11),
        ("see /re", 4),
        ("/mode x", 5),
    ] {
        assert_eq!(listed(text, at), None, "{text}");
    }
}

#[test]
fn the_list_is_skills_first_and_says_where_a_command_goes() -> Result<(), &'static str> {
    let known = known(&["review", "deep-review", "notes"]);
    let mut list = listed("see /re", 7).ok_or("no list")?;
    assert_eq!(list.pick(&known), Some(Pick::Row("review".into())));
    assert_eq!(
        drawn(&list, 80),
        [
            "  skills · enter picks · esc closes",
            "▸ /review       .writfold/skills/review.toml       5be1…c20a",
            "  /deep-review  .writfold/skills/deep-review.toml  5be1…c20a",
            "  /resume  at the start of a prompt",
            "  /reports  at the start of a prompt",
        ]
    );
    list.key(Key::Down, &known);
    list.key(Key::Down, &known);
    assert_eq!(list.pick(&known), Some(Pick::Row("deep-review".into())));
    // The same word keeps the focus, and another letter begins at the top.
    let same = open(draft("see /re"), 7, Some(list.clone()), &known);
    assert_eq!(same.as_ref(), Some(&list));
    let grown = open(draft("see /rev"), 8, Some(list), &known);
    assert_eq!(
        grown.and_then(|list| list.pick(&known)),
        Some(Pick::Row("review".into()))
    );
    let only = listed("see /mod", 8).ok_or("no list")?;
    assert!(!only.lists(&known.declared));
    assert_eq!(
        drawn(&only, 80),
        [
            "  /mode  at the start of a prompt",
            "  /model  at the start of a prompt"
        ]
    );
    let off = listed("see /bro", 8).ok_or("no list")?;
    assert!(matches!(off.pick(&known), Some(Pick::Off(_))));
    Ok(())
}

/// Numbers that look like chance and are the same every time.
struct Chance(u64);

impl Chance {
    fn below(&mut self, most: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % most.max(1) as u64).unwrap_or(0)
    }
}

const PARTS: [&str; 18] = [
    "/review",
    "/notes",
    "/re",
    "/model",
    "/kb",
    "/x",
    "/home/u",
    "a/b",
    " ",
    " ",
    "\n",
    "review",
    "(",
    ")",
    ",",
    "é",
    "/",
    "https://a/review",
];

/// Over generated drafts: what is marked is whole, typed by keys and a
/// declared skill, or the command the line runs; the skills to load are
/// those marked, each once; and a skill that stands as a word is missed only
/// where the line is a command's or is not sent.
#[test]
fn marked_if_and_only_if_it_acts() {
    let mut chance = Chance(0x9e37_79b9_7f4a_7c15);
    let known = known(&["review", "re", "notes"]);
    let mut named = 0;
    for _ in 0..20_000 {
        let text: String = (0..chance.below(9))
            .map(|_| PARTS[chance.below(PARTS.len())])
            .collect();
        let place = |at: usize| {
            (0..=at)
                .rev()
                .find(|&at| text.is_char_boundary(at))
                .unwrap_or(0)
        };
        let from = place(chance.below(text.len() + 1));
        let to = place((from + chance.below(8)).min(text.len()));
        let pasted: Vec<Range> = Some((from, to))
            .filter(|(a, b)| a < b)
            .into_iter()
            .collect();
        let folds = if chance.below(2) == 0 {
            pasted.clone()
        } else {
            Vec::new()
        };
        let prompt = chance.below(4) == 0;
        let draft = Draft {
            text: &text,
            inert: &pasted,
            folds: &folds,
            taken: &[],
            prompt,
        };
        let found = super::acts(draft, &known);
        let mut marked = BTreeSet::new();
        for one in &found.named {
            let (from, to) = one.span.range();
            assert_eq!(text.get(from..to), Some(format!("/{}", one.id).as_str()));
            assert!(known.has(&one.id));
            assert!(
                !pasted.iter().any(|&(a, b)| a < to && b > from),
                "{draft:?}"
            );
            marked.insert(one.id.clone());
        }
        let ids = found.ids();
        assert_eq!(ids.len(), marked.len(), "{draft:?}");
        assert_eq!(ids.into_iter().collect::<BTreeSet<_>>(), marked);
        let runs = !prompt && slash::parse(&text).is_ok();
        assert_eq!(found.command.is_some(), runs, "{draft:?}");
        assert!(!runs || found.named.is_empty(), "{draft:?}");
        let stays =
            !prompt && !found.leads && matches!(slash::parse(&text), Err(Refused::Unknown(_)));
        assert!(!stays || found.places().is_empty(), "{draft:?}");
        if pasted.is_empty() && !stays && !runs {
            let words = text
                .split_whitespace()
                .filter(|word| *word == "/review")
                .count();
            let seen = found.named.iter().filter(|one| one.id == "review").count();
            assert!(seen >= words, "{draft:?}");
        }
        named += found.named.len();
    }
    assert!(named > 1_000, "{named}");
}

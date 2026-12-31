//! For every block the scene makes from a model's or a program's words, no
//! row drawn from it holds a byte a terminal acts on (#1315).
use crate::cells::{Draw, Room};
use crate::{
    layout::{self},
    scene::Scene,
    tape::cells,
    transcript::transcript,
};
use writfold_harness::{
    bus::Sender,
    event::View,
    id::{AgentId, CallId},
    site::{Parts, Site},
    tool::Status,
};

const LETTERS: &[&str] = &[
    "a", "b c", " ", "\n", "\r", "\t", "\u{1b}", "[2J", "]0;t", "\u{7}", "\u{0}", "\u{8}", "\u{c}",
    "\u{7f}", "\u{9b}", "\u{85}", "\u{200e}", "\u{202e}", "\u{2066}", "\u{2069}", "\u{61c}", "```",
    "`", "**", "# ", "- ", "> ", "[l](", ")", "(", "漢", "|",
];

/// A fixed sequence, so a failure is repeatable.
struct Words(u64);

impl Words {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n as u64).unwrap_or(0)
    }

    fn word(&mut self) -> String {
        let len = self.below(24);
        (0..len)
            .map(|_| LETTERS[self.below(LETTERS.len())])
            .collect()
    }
}

fn views(words: &mut Words) -> Vec<View> {
    let (main, child) = (AgentId::MAIN, AgentId(1));
    let call = CallId(1);
    vec![
        View::AgentAdded {
            agent: child,
            parent: Some(main),
            name: words.word(),
        },
        View::AgentStatus {
            agent: child,
            status: words.word(),
        },
        View::Prompt {
            agent: main,
            text: words.word(),
            places: vec![(0, 1), (2, 5)],
            blocks: Vec::new(),
        },
        View::Delta {
            agent: main,
            text: words.word(),
        },
        View::Text {
            agent: main,
            text: words.word(),
        },
        View::CallStarted {
            agent: child,
            call,
            tool: words.word(),
            subject: words.word(),
        },
        View::CallOutput {
            call,
            chunk: words.word(),
        },
        View::CallOutput {
            call,
            chunk: words.word(),
        },
        View::CallFinished {
            pictures: Vec::new(),
            call,
            status: Status::Error,
            trailer: words.word(),
            did: Vec::new(),
        },
    ]
    .into_iter()
    .chain(said(words))
    .collect()
}

/// What the harness says about them: a refusal, a notice, injected text and
/// mail.
fn said(words: &mut Words) -> Vec<View> {
    let (main, child) = (AgentId::MAIN, AgentId(1));
    let mail = Sender::Agent(child);
    vec![
        View::Refused {
            agent: main,
            call: None,
            site: Site::PreTool,
            reason: words.word(),
            fix: Some(words.word()),
            head: Some((words.word(), words.word())),
            parts: Some(Parts {
                rule: Some(words.word()),
                owes: Some(words.word()),
                file: Some(words.word()),
                deny: true,
                times: 2,
                carried: false,
                brought: Vec::new(),
            }),
        },
        View::Notice {
            agent: main,
            text: words.word(),
        },
        View::Injected {
            agent: main,
            source: words.word(),
            text: words.word(),
        },
        View::Loaded {
            skill: words.word(),
            text: words.word(),
        },
        View::RequestFailed {
            agent: main,
            request: 1,
            reason: words.word(),
        },
        View::MailQueued {
            from: mail,
            to: main,
            text: words.word(),
        },
        View::MailBounced {
            from: mail,
            to: main,
            text: words.word(),
            reason: words.word(),
        },
        View::MailRefused {
            from: mail,
            to: words.word(),
            text: words.word(),
            reason: words.word(),
        },
        View::Waiting {
            texts: vec![words.word()],
            blocks: Vec::new(),
        },
    ]
}

fn acted_on(text: &str) -> bool {
    text.chars().any(|c| {
        c.is_control()
            || matches!(c, '\u{200e}' | '\u{200f}' | '\u{061c}')
            || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    })
}

#[test]
fn no_drawn_row_holds_what_a_terminal_acts_on() {
    let mut words = Words(0x9e37_79b9_7f4a_7c15);
    for turn in 0..400 {
        let mut scene = Scene::default();
        let room = Room {
            draw: Draw::Full,
            width: 20 + words.below(100),
            measure: cells,
        };
        for view in views(&mut words) {
            scene.apply(&view);
            let mut rows = transcript(&scene, room, None);
            rows.extend(transcript(&scene, room, Some(AgentId(1))));
            for block in &scene.blocks {
                rows.extend(layout::lines(block, room));
            }
            for row in rows {
                assert!(
                    !acted_on(&row.text),
                    "turn {turn}: {view:?}: {:?}",
                    row.text
                );
            }
        }
        for (text, _) in &scene.waiting {
            assert!(!acted_on(&text.replace('\n', "")), "{text:?}");
        }
    }
}

#[test]
fn a_line_end_and_a_tab_keep_their_meaning() {
    assert_eq!(super::drawn("a\tb\r\nc\rd\u{1b}"), "a    b\nc\\rd\\x1b");
}

/// Only a fenced block of a reply and a program's output keep the cells of a
/// tab; one the text itself holds is shown as text (#1325).
#[test]
fn tab_cells_are_only_for_what_a_copy_gives_back() {
    use crate::tab::CELLS;
    let text = "\tprose\n```\n\tcode\n```\n\tafter";
    let want = format!("    prose\n```\n{CELLS}code\n```\n    after");
    assert_eq!(super::reply(text), want);
    assert_eq!(super::output("a\tb"), format!("a{CELLS}b"));
    assert_eq!(super::output("\u{fdd0}"), "\\u{fdd0}");
}

/// What an edit adds is read by no one else when no box opens: what draws
/// as nothing is named there, and nowhere else in its rows.
#[test]
fn an_edits_added_rows_name_what_draws_as_nothing() {
    let text = "1 - a\u{200b}b\n1 + a\u{200b}b\u{ad}\n a\u{200b}";
    let rows = super::edit(text);
    assert_eq!(rows, "1 - a\u{200b}b\n1 + a\\u{200b}b\\u{00ad}\n a\u{200b}");
}

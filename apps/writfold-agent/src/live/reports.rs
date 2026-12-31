//! `/reports` on the loop's side (#890): the drafts listed under the prompt,
//! the box that shows one as it would be posted, and what its answers do.
mod edit;
mod held;
pub mod send;

pub use held::Rules;

use super::{Live, Msg};
use crate::{
    inline::Inline,
    present::{Present, Step},
    session::Where,
    wake::{Bell, channel},
};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use writfold_core::native::report::{State, Verdict, Why};
use writfold_harness_view::{
    clock::Cause,
    drafts::{Drafts, Listed},
    review_box::{Choice, Review},
    scene::Scene,
    slash::Command,
};
use writfold_kb::report::{self, Record};

/// What the session's thread is asked to do with a draft, under which rules.
pub struct Job {
    pub what: What,
    pub rules: Rules,
}

pub enum What {
    /// Post it: the operator approved the bytes with this digest.
    Post { id: String, digest: String },
    /// Post it without a box, if `held` allows: the turn that made it ended.
    Held { id: String },
    /// Look on the tracker for one a send left `sending`.
    Settle { id: String },
}

/// What came of it, as the block says it.
pub struct Said {
    pub head: String,
    pub rows: Vec<String>,
}

/// Where the drafts are, and whether the open list was read.
pub struct Reports {
    kb: PathBuf,
    cwd: PathBuf,
    read: bool,
    /// What the session's thread still owes an answer to.
    asked: Vec<Receiver<Said>>,
    held: held::Held,
    /// The list that is being read.
    reading: Option<Receiver<Drafts>>,
    wake: Bell,
}

/// `22 Dec 14:02` of `2026-12-22T14:02:11Z`.
fn when(at: &str) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let month = (at.get(5..7))
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| MONTHS.get(m.wrapping_sub(1)));
    match (at.get(8..10), month, at.get(11..16)) {
        (Some(day), Some(month), Some(time)) => format!("{day} {month} {time}"),
        _ => at.to_owned(),
    }
}

/// What became of a draft that no longer waits.
fn settled(record: &Record) -> Option<String> {
    let issue = record.issue.as_deref().map(|url| {
        let number = url.rsplit('/').next().unwrap_or(url);
        format!("#{}", number.trim_start_matches('#'))
    });
    let issue = issue.unwrap_or_else(|| "an issue".to_owned());
    match record.state {
        State::Draft | State::Opened | State::Sending => None,
        State::Sent => Some(format!("sent as {issue}")),
        State::Known => Some(format!("already on the tracker as {issue}")),
        State::Dropped => Some("dropped".to_owned()),
    }
}

fn listed(record: &Record) -> Listed {
    let right = match (record.by.as_str(), record.seen.len()) {
        _ if record.state == State::Sending => "not confirmed".to_owned(),
        ("host", _) => "host".to_owned(),
        (_, 1) => String::new(),
        (_, 2) => "twice".to_owned(),
        (_, n) => format!("{n} times"),
    };
    Listed {
        id: record.id.clone(),
        when: when(record.seen.first().map_or("", |seen| &seen.at)),
        about: record.about.clone(),
        kind: record.kind.word().to_owned(),
        title: record.title.clone(),
        right,
        off: settled(record),
    }
}

/// The list, newest first.
fn list(kb: &Path, cwd: &Path) -> Drafts {
    let all = match report::drafts_at(kb, cwd) {
        Ok(drafts) => drafts.all(),
        Err(why) => {
            return Drafts {
                header: format!("{why} · esc closes"),
                all: Vec::new(),
            };
        }
    };
    let header = match all.is_empty() {
        true => "no report drafts · esc closes",
        false => "reports drafted here · enter reviews one · ctrl+o reads it whole · esc closes",
    };
    Drafts {
        header: header.to_owned(),
        all: all.iter().rev().map(listed).collect(),
    }
}

fn state(kb: &Path, cwd: &Path, id: &str) -> Option<State> {
    let drafts = report::drafts_at(kb, cwd).ok()?;
    Some(drafts.load(id).ok()??.state)
}

/// How the draft would go, with `gh` signed in or without it.
fn how(through_gh: bool, note: &mut impl FnMut(&str, String)) {
    if through_gh {
        note(
            "sends",
            "the title and the text above and nothing else, as you, through gh, outside the sandbox with the network".to_owned(),
        );
        note(
            "first",
            "the tracker is searched for the fingerprint; a match is not posted again".to_owned(),
        );
    } else {
        note(
            "sends",
            "nothing: gh is missing or not signed in; you get the tracker's new-issue address with this title and, when it fits, the text".to_owned(),
        );
    }
}

/// The box of a draft, or why it has none.
fn review(kb: &Path, cwd: &Path, (id, rules): (&str, &Rules)) -> Result<Review, String> {
    let drafts = report::drafts_at(kb, cwd).map_err(|why| why.to_string())?;
    let prepared = report::prepare(&drafts, id, &rules.said.deny).map_err(|why| why.to_string())?;
    let record = &prepared.record;
    let mut notes = Vec::new();
    let mut note = |name: &str, says: String| notes.push((name.to_owned(), says));
    let post = match report::verdict(&prepared, rules.standing, false) {
        Verdict::Send | Verdict::Ask => {
            let through = report::Gh::default().signed_in();
            how(through, &mut note);
            Some(match through {
                true => "Yes, post this report".to_owned(),
                false => "Open it in the browser, filled in".to_owned(),
            })
        }
        Verdict::Refuse(Why::NotOurs) => {
            let to = match record.source {
                report::Source::Mcp => "the MCP server's author",
                _ => "this project: record it with `writfold kb propose ticket`",
            };
            note(
                "not ours",
                format!("not for Writfold's tracker; it belongs to {to}"),
            );
            None
        }
        Verdict::Refuse(Why::Denied) => {
            for hit in &prepared.findings {
                note("deny list", format!("line {}: rule {}", hit.line, hit.rule));
            }
            None
        }
        Verdict::Refuse(Why::Off | Why::Unresolved | Why::Closed) => {
            let state = settled(record).unwrap_or_else(|| "reports are off".to_owned());
            return Err(format!("report {id}: {state}"));
        }
    };
    note("without it", "the draft stays on this machine".to_owned());
    Ok(Review {
        id: record.id.clone(),
        digest: prepared.digest.clone(),
        question: format!("report: post this as a public issue on {}?", rules.said.to),
        title: prepared.title,
        body: prepared.body,
        notes,
        post,
        ..Review::default()
    })
}

impl Reports {
    pub fn new(at: &Where, rules: Rules, wake: &Bell) -> Self {
        Reports {
            kb: at.kb.clone(),
            cwd: at.cwd.clone(),
            read: false,
            asked: Vec::new(),
            held: held::Held::new(at, rules, wake),
            reading: None,
            wake: wake.clone(),
        }
    }

    /// Say what a send came to, once it has.
    pub fn hear(&mut self, present: &mut Present, scene: &mut Scene) {
        self.asked.retain(|from| match from.try_recv() {
            Ok(said) => {
                scene.reported(&said.head, &said.rows);
                present.clock.mark(Cause::Stream);
                false
            }
            Err(why) => why == std::sync::mpsc::TryRecvError::Empty,
        });
    }

    fn ask(&mut self, live: &Live, what: What) {
        let rules = self.held.rules.clone();
        let job = Job { what, rules };
        let (to, from) = channel(&self.wake);
        if live.to.send(Msg::Report((job, to))).is_ok() {
            self.asked.push(from);
        }
    }

    /// Have the drafts read when the list opens, and post what `held` posts.
    /// `came`: the session has said something since the last look.
    pub fn poll(&mut self, present: &mut Present, live: &Live, (busy, came): (bool, bool)) {
        self.held(live, (busy, came));
        let choosing = present.choosing_report();
        if choosing && !self.read {
            let (to, from) = channel(&self.wake);
            let (kb, cwd) = (self.kb.clone(), self.cwd.clone());
            // A list that was closed meanwhile takes no answer.
            crate::runtime::spawn_blocking(move || drop(to.send(list(&kb, &cwd))));
            self.reading = Some(from);
            present.drafts = Drafts {
                header: "reading the report drafts… · esc closes".to_owned(),
                all: Vec::new(),
            };
            present.clock.mark(Cause::Stream);
        }
        self.read = choosing;
        if let Some(found) = self.reading.as_ref().and_then(|from| from.try_recv().ok()) {
            (present.drafts, self.reading) = (found, None);
            present.clock.mark(Cause::Stream);
        }
    }

    /// `/reports ID` opens a box; an answer of the box acts. A send waits
    /// for no turn: while one runs it is refused, and the box stays.
    pub fn step<W: Write>(
        &mut self,
        step: Step,
        (present, screen): (&mut Present, &mut Inline<W>),
        (scene, live, busy): (&mut Scene, &Live, bool),
    ) {
        match step {
            Step::Slash(Command::Report(Some(id))) => self.open(present, scene, (live, &id)),
            Step::Report(Choice::Edit) => self.edit((present, screen), scene, live),
            Step::Report(Choice::Post) if busy => {
                present.say("a turn is running: post it when it has ended".to_owned());
            }
            Step::Report(choice) => self.choose(present, scene, (live, choice)),
            _ => {}
        }
    }

    /// Open the box on the draft `id`; one a send left `sending` is looked
    /// for on the tracker first.
    fn open(&mut self, present: &mut Present, scene: &mut Scene, (live, id): (&Live, &str)) {
        if state(&self.kb, &self.cwd, id) == Some(State::Sending) {
            scene.note(&format!(
                "report {id}: looking for it on the tracker\u{2026}"
            ));
            self.ask(live, What::Settle { id: id.to_owned() });
        } else {
            match review(&self.kb, &self.cwd, (id, &self.held.rules)) {
                Ok(review) => present.show_review(review),
                Err(why) => scene.note(&writfold_harness_view::decide::escape(&why)),
            }
        }
        present.clock.mark(Cause::Input);
    }

    /// The draft in the box, in the operator's editor; the box then shows
    /// what it holds now.
    fn edit<W: Write>(
        &mut self,
        (present, screen): (&mut Present, &mut Inline<W>),
        scene: &mut Scene,
        live: &Live,
    ) {
        let Some(id) = present.reviewed().map(str::to_owned) else {
            return;
        };
        let done = edit::editor().and_then(|editor| {
            edit::edit((&self.kb, &self.cwd), &id, |file| {
                let run = || edit::run(&editor, file);
                present.lend(screen, run).map_err(|why| why.to_string())?
            })
        });
        if let Err(why) = done {
            let why = format!("report {id}: {why}");
            scene.note(&writfold_harness_view::decide::escape(&why));
        }
        self.open(present, scene, (live, &id));
    }

    /// What an answer of the box does.
    fn choose(
        &mut self,
        present: &mut Present,
        scene: &mut Scene,
        (live, choice): (&Live, Choice),
    ) {
        let Some(review) = present.close_review() else {
            return;
        };
        let id = &review.id;
        let said = match choice {
            Choice::Keep => format!("report {id} kept; nothing was sent"),
            Choice::Drop => {
                match report::drafts_at(&self.kb, &self.cwd)
                    .and_then(|drafts| report::drop_draft(&drafts, id))
                {
                    Ok(()) => format!("report {id} dropped; nothing was sent"),
                    Err(why) => format!("report {id} was not dropped: {why}"),
                }
            }
            Choice::Post => {
                let digest = review.digest.clone();
                self.ask(
                    live,
                    What::Post {
                        id: id.clone(),
                        digest,
                    },
                );
                format!("report {id}: sending\u{2026}")
            }
            // The editor's, above.
            Choice::Edit => return,
        };
        scene.note(&writfold_harness_view::decide::escape(&said));
        present.clock.mark(Cause::Input);
    }
}

//! `/reports` on the loop's side (#890): the drafts listed under the prompt,
//! the box that shows one as it would be posted, and what its answers do.
mod edit;

use crate::{
    inline::Inline,
    present::{Present, Step},
    session::Where,
};
use std::io::Write;
use std::path::{Path, PathBuf};
use writfold_core::native::approval::Standing;
use writfold_core::native::report::{State, Verdict, Why};
use writfold_harness_view::{
    clock::Cause,
    drafts::{Drafts, Listed},
    review_box::{Choice, Review},
    scene::Scene,
    slash::Command,
};
use writfold_kb::{
    deliver::config::Deny,
    report::{self, Record},
};

/// Where the drafts are, and whether the open list was read.
pub struct Reports {
    kb: PathBuf,
    cwd: PathBuf,
    read: bool,
}

/// The operator's deny list for reports; none is configured yet (#892).
fn deny() -> Deny {
    Deny {
        audience: "report".to_owned(),
        path: None,
        rules: Vec::new(),
    }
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
        State::Draft | State::Opened => None,
        State::Sending => Some("a send was not confirmed".to_owned()),
        State::Sent => Some(format!("sent as {issue}")),
        State::Known => Some(format!("already on the tracker as {issue}")),
        State::Dropped => Some("dropped".to_owned()),
    }
}

fn listed(record: &Record) -> Listed {
    let right = match (record.by.as_str(), record.seen.len()) {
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

/// The box of a draft, or why it has none.
fn review(kb: &Path, cwd: &Path, id: &str) -> Result<Review, String> {
    let drafts = report::drafts_at(kb, cwd).map_err(|why| why.to_string())?;
    let prepared = report::prepare(&drafts, id, &deny()).map_err(|why| why.to_string())?;
    let record = &prepared.record;
    let mut notes = Vec::new();
    let mut note = |name: &str, says: String| notes.push((name.to_owned(), says));
    let post = match report::verdict(&prepared, Standing::Ask, false) {
        Verdict::Send | Verdict::Ask => {
            note(
                "sends",
                "the title and the text above and nothing else, as you, through gh".to_owned(),
            );
            note(
                "first",
                "the tracker is searched for the fingerprint; a match is not posted again"
                    .to_owned(),
            );
            Some("Yes, post this report".to_owned())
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
        question: format!(
            "report: post this as a public issue on {}?",
            report::TRACKER
        ),
        title: prepared.title,
        body: prepared.body,
        notes,
        post,
        ..Review::default()
    })
}

impl Reports {
    pub fn new(at: &Where) -> Self {
        Reports {
            kb: at.kb.clone(),
            cwd: at.cwd.clone(),
            read: false,
        }
    }

    /// Read the drafts when the list opens.
    pub fn poll(&mut self, present: &mut Present) {
        let choosing = present.choosing_report();
        if choosing && !self.read {
            present.drafts = list(&self.kb, &self.cwd);
            present.clock.mark(Cause::Stream);
        }
        self.read = choosing;
    }

    /// `/reports ID` opens a box; an answer of the box acts.
    pub fn step<W: Write>(
        &self,
        step: Step,
        (present, screen): (&mut Present, &mut Inline<W>),
        scene: &mut Scene,
    ) {
        match step {
            Step::Slash(Command::Report(id)) => self.open(present, scene, &id),
            Step::Report(Choice::Edit) => self.edit((present, screen), scene),
            Step::Report(choice) => self.choose(present, scene, choice),
            _ => {}
        }
    }

    /// Open the box on the draft `id`.
    fn open(&self, present: &mut Present, scene: &mut Scene, id: &str) {
        match review(&self.kb, &self.cwd, id) {
            Ok(review) => present.show_review(review),
            Err(why) => scene.note(&writfold_harness_view::decide::escape(&why)),
        }
        present.clock.mark(Cause::Input);
    }

    /// The draft in the box, in the operator's editor; the box then shows
    /// what it holds now.
    fn edit<W: Write>(&self, (present, screen): (&mut Present, &mut Inline<W>), scene: &mut Scene) {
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
        self.open(present, scene, &id);
    }

    /// What an answer of the box does.
    fn choose(&self, present: &mut Present, scene: &mut Scene, choice: Choice) {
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
            Choice::Post => format!("report {id}: not built yet; nothing was sent"),
            // The editor's, above.
            Choice::Edit => return,
        };
        scene.note(&writfold_harness_view::decide::escape(&said));
        present.clock.mark(Cause::Input);
    }
}

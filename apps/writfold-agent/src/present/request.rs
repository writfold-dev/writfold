//! The whole request in the pager (`Ctrl+O` while a request waits, #551).
use super::{Pager, Present, Showing, Size};
use crate::{edge::Page as Key, inline::Inline, look::Sheet};
use std::io::{self, Write};
use writfold_harness_view::cells::{Room, fit_line, joined};
use writfold_harness_view::{
    decide,
    line::{Line, Tone},
    paste_view,
    place::RowMeta,
    result,
    scene::Scene,
    slash,
    sticky::Anchors,
    transcript::transcript_with_meta,
};

/// A title, then the text: an added or removed line on its fill, anything
/// else wrapped. For `"paste"` sheets, draws the paste behind `│` with dim
/// line numbers and P10 safety (#1465).
fn text_rows(page: &Sheet, room: Room) -> Vec<Line> {
    if page.name == "paste" {
        let number = page
            .title
            .strip_prefix("paste ")
            .and_then(|s| s.split_whitespace().next())
            .and_then(|n| n.parse::<usize>().ok())
            .unwrap_or(1);
        let edited = page.title.contains("edited");
        let raw = page.rows.join("\n");
        let pb = writfold_harness::event::PasteBlock {
            from: 0,
            to: raw.len(),
            number,
            edited,
        };
        return paste_view::expanded_paste_rows(pb, &raw, room);
    }
    let title = Line::new(Tone::Strong, decide::escape(&page.title));
    let mut out = vec![fit_line(title, room)];
    if page.rows.first().is_some_and(|row| !row.is_empty()) {
        out.push(Line::new(Tone::Plain, ""));
    }
    for row in &page.rows {
        let row = decide::escape(row);
        if page.name == "diff" && result::diff_rows(&mut out, &row, room).is_some() {
            continue;
        }
        let wrapped = joined(&row, room.width, room.measure).into_iter();
        out.extend(wrapped.map(|(joins, row)| Line::new(Tone::Plain, row).laid(0, joins)));
    }
    out
}

impl Showing {
    /// The word the pager's last row begins with.
    pub(super) fn name(self) -> &'static str {
        match self {
            Showing::Help => "help",
            Showing::Text | Showing::Request | Showing::Transcript => "output",
        }
    }
}

impl Present {
    /// Open the pager: on the request in front, if one waits (read from its
    /// top), else on a paste under the cursor (#1465), else on the definition
    /// a list is on, else on the transcript (at its end).
    pub(super) fn open_pager(&mut self, scene: &Scene, size: Size) -> Pager {
        let mut pager = Pager::default();
        let paste_sheet = self.surface.held_paste().map(|(block, slice)| {
            let edited = if block.edited { " edited" } else { "" };
            Sheet {
                name: "paste",
                title: format!("paste {}{edited}", block.number),
                rows: slice
                    .strip_suffix('\n')
                    .unwrap_or(slice)
                    .split('\n')
                    .map(str::to_owned)
                    .collect(),
            }
        });
        let definition = self.definition(scene).map(|def| Sheet {
            name: "definition",
            title: format!("{} · {}", def.id, def.file),
            rows: def.text.lines().map(str::to_owned).collect(),
        });
        self.reading = self.review_sheet().or(paste_sheet).or(definition);
        self.showing = match scene.front() {
            Some(_) => Showing::Request,
            None if self.reading.is_some() => Showing::Text,
            None => Showing::Transcript,
        };
        if self.showing != Showing::Transcript {
            let total = self.pager_rows(scene, self.room(size), None).0.len();
            pager.moved(Key::Top, total, size.height.saturating_sub(1).max(1));
        }
        pager
    }

    /// The word the pager's last row begins with.
    pub(super) fn shows(&self) -> &'static str {
        match (&self.reading, self.showing) {
            (Some(page), Showing::Text) => page.name,
            (_, showing) => showing.name(),
        }
    }

    /// Open the pager on `page`, at its top.
    pub fn read<W: Write>(
        &mut self,
        page: Sheet,
        screen: &mut Inline<W>,
        scene: &Scene,
        size: Size,
    ) -> io::Result<()> {
        self.page_on(page, scene, size);
        self.out_overlay(screen, true)
    }
}

/// Clear notices left by a previous paste when the mail draft changes (#1804).
pub(super) fn clear_mail_news(present: &mut Present) {
    present.refused = None;
    (present.fields.news.unseen, present.fields.news.folded) = Default::default();
    present.fields.news.removed = None;
    present.fields.news.secret = None;
}

/// A prompt on one row of a list, with what a terminal would act on named.
pub(super) fn flat(text: &str) -> String {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    writfold_harness_view::inert::shown(&words, " ", &[]).text
}

pub(super) fn open_pager_anchored<W: Write>(
    present: &mut Present,
    screen: &mut Inline<W>,
    scene: &Scene,
    size: Size,
) -> io::Result<super::Step> {
    let top_place = screen
        .full
        .as_ref()
        .and_then(|f| f.top_place(&|i| present.composer.open_meta(i)));
    let mut pager = present.open_pager(scene, size);
    if present.showing == Showing::Transcript
        && let Some(place) = top_place
    {
        pager = Pager::open_at(place);
    }
    present.pager = Some(pager);
    present
        .out_overlay(screen, true)
        .map(|()| super::Step::Continue)
}

/// `/find TEXT`: open the transcript pager with search active (#1802).
pub(super) fn open_find<W: Write>(
    present: &mut Present,
    step: super::Step,
    screen: &mut Inline<W>,
    scene: &Scene,
    size: Size,
) -> io::Result<super::Step> {
    let super::Step::Slash(writfold_harness_view::slash::Command::Find(query)) = step else {
        return Ok(step);
    };
    let searching = query.is_empty();
    present.reading = None;
    present.showing = Showing::Transcript;
    let room = present.room(size);
    let (rows, anchors, metas) = pager_rows_with_meta(present, scene, room, None);
    let mut pager = Pager::default();
    pager.set_anchors(anchors);
    let page = size.height.saturating_sub(1).max(1);
    pager.start_find(query, Some(scene), None, &rows, &metas, page);
    present.pager = Some(pager);
    crate::edge::open_pager_mode(&mut present.reader, searching);
    present.out_overlay(screen, true)?;
    Ok(super::Step::Continue)
}

impl Present {
    /// The pager on `page`, on a screen that is already over the
    /// transcript.
    pub(super) fn page_on(&mut self, page: Sheet, scene: &Scene, size: Size) {
        let mut pager = Pager::default();
        self.reading = Some(page);
        self.showing = Showing::Text;
        let total = self.pager_rows(scene, self.room(size), None).0.len();
        pager.moved(Key::Top, total, size.height.saturating_sub(1).max(1));
        self.pager = Some(pager);
        self.reader.open_pager();
    }

    /// The request's command counts as read in the box as far as the pager
    /// has shown it (#1309).
    pub(super) fn read_in_pager(
        &mut self,
        pager: &Pager,
        scene: &Scene,
        room: Room,
        (total, height): (usize, usize),
    ) {
        if self.showing != Showing::Request {
            return;
        }
        let (_, end, _) = pager.window(total, height.saturating_sub(1).max(1));
        let Some(boxed) = self.ask.boxed.as_mut() else {
            return;
        };
        if let Some(ask) = boxed.asked(&scene.asks) {
            boxed.read_to(decide::command_seen(ask, room, end));
        }
    }

    /// The rows the pager shows: the request in front, whole, while one
    /// waits and Ctrl+O opened it; an opened task's output; or the transcript.
    pub(super) fn pager_rows(
        &self,
        scene: &Scene,
        room: Room,
        only: Option<writfold_harness_view::picker::Item>,
    ) -> (Vec<Line>, Anchors) {
        let (rows, anchors, _) = pager_rows_with_meta(self, scene, room, only);
        (rows, anchors)
    }
}

/// [`Present::pager_rows`] together with per-row [`RowMeta`] (#1798, #1802, #1467).
pub(super) fn pager_rows_with_meta(
    present: &Present,
    scene: &Scene,
    room: Room,
    only: Option<writfold_harness_view::picker::Item>,
) -> (Vec<Line>, Anchors, Vec<RowMeta>) {
    if present.showing == Showing::Help {
        let rows = slash::help_with(crate::VERSION, crate::terminal::kitty_active()).into_iter();
        return (
            rows.map(|line| fit_line(line, room)).collect(),
            Anchors::default(),
            Vec::new(),
        );
    }
    if let Some(page) = (present.reading.as_ref()).filter(|_| present.showing == Showing::Text) {
        return (text_rows(page, room), Anchors::default(), Vec::new());
    }
    if let Some(writfold_harness_view::picker::Item::Task(id)) = only {
        let lines = present.tasks.full_output(id);
        let mut out = Vec::new();
        for row in &lines {
            let row = decide::escape(row);
            let wrapped = joined(&row, room.width, room.measure).into_iter();
            out.extend(wrapped.map(|(joins, row)| Line::new(Tone::Plain, row).laid(0, joins)));
        }
        return (out, Anchors::default(), Vec::new());
    }
    let open = (present.ask.boxed.as_ref()).and_then(|boxed| boxed.asked(&scene.asks));
    let agent = match only {
        Some(writfold_harness_view::picker::Item::Agent(a)) => Some(a),
        _ => None,
    };
    match (open.or(scene.front())).filter(|_| present.showing == Showing::Request) {
        Some(ask) => (
            decide::whole(ask, &scene.name(ask.agent), room),
            Anchors::default(),
            Vec::new(),
        ),
        None => transcript_with_meta(scene, room, agent),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diff_is_drawn_as_an_edit_is() {
        let page = Sheet {
            name: "diff",
            title: "HEAD 4f2a91c against the work tree · 1 file · +1 −1 · 0 untracked".into(),
            rows: ["", "src/a.rs", "92 - old", "92 + new"]
                .map(String::from)
                .into(),
        };
        for width in [100, 60] {
            let rows = text_rows(
                &page,
                Room {
                    draw: writfold_harness_view::cells::Draw::Full,
                    width,
                    measure: |_| 1,
                },
            );
            let text: Vec<String> = rows.iter().map(|row| row.text.clone()).collect();
            assert!(text[0].starts_with("HEAD 4f2a91c against the work tree"));
            assert_eq!(text[1..3], ["", "src/a.rs"]);
            assert_eq!(text[3].trim_end(), "      92 - old");
            assert_eq!(text[4].trim_end(), "      92 + new");
            assert_ne!(rows[3], rows[4]);
        }
    }
}

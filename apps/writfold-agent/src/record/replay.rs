//! Deterministic replay of `WRITFOLD_RECORD` JSONL recordings (#1797).
//!
//! Reads no wall clock and no environment variables: every terminal theme,
//! geometry, view batch, stamped key, and frame paint comes purely from the
//! recording.
use super::Entry;
use crate::{
    edge::{Input, look::RawEvent, words::Said},
    inline::{BEGIN, END, Inline},
    present::{Present, Size},
    theme::{Depth, Theme},
};
use crossterm::event::{Event as TermEvent, KeyEvent, KeyModifiers};
use std::{collections::BTreeSet, io, sync::Arc};
use writfold_harness::id::AgentId;
use writfold_harness_view::{clock::Cause, scene::Scene};

/// Deterministic outputs of replaying one recording.
#[cfg(test)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Replayed {
    /// Synchronized frames (`\x1b[?2026h ... \x1b[?2026l`) painted during replay.
    pub frames: Vec<Vec<u8>>,
    /// Raw terminal byte stream written by `Inline`.
    pub raw: Vec<u8>,
    /// Non-`Continue` steps produced by the owner during replay.
    pub steps: Vec<String>,
    /// Prompt draft text at the end of the replay.
    pub final_draft: String,
    /// Agent picker mode at the end of the replay.
    pub picker_mode: String,
    /// Whether any decision box answered during replay.
    pub answered: usize,
}

#[cfg(test)]
fn parse_depth(name: &str) -> Depth {
    match name {
        "none" => Depth::None,
        "ansi16" => Depth::Ansi16,
        "ansi256" => Depth::Ansi256,
        _ => Depth::True,
    }
}

/// Extract every synchronized frame (`BEGIN .. END`) from a raw terminal byte stream.
#[cfg(test)]
pub fn extract_sync_frames(raw: &[u8]) -> Vec<Vec<u8>> {
    let begin = BEGIN.as_bytes();
    let end = END.as_bytes();
    let mut frames = Vec::new();
    let mut at = 0;
    while let Some(rel_start) = find_bytes(&raw[at..], begin) {
        let start = at + rel_start;
        let body = start + begin.len();
        let Some(rel_end) = find_bytes(&raw[body..], end) else {
            break;
        };
        let finish = body + rel_end + end.len();
        frames.push(raw[start..finish].to_vec());
        at = finish;
    }
    frames
}

#[cfg(test)]
fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

#[cfg(test)]
struct ReplayHost {
    screen: Inline<Vec<u8>>,
    present: Present,
    scene: Scene,
    size: Size,
    busy: bool,
    steps: Vec<String>,
    answered: usize,
}

#[cfg(test)]
fn init_replay(header: Entry) -> io::Result<ReplayHost> {
    let Entry::Header {
        width,
        height,
        full,
        moves,
        markdown,
        mouse,
        depth,
        ascii,
        light,
        cursor_row,
        keyed,
        cut_at,
        opening,
        fields,
        notes,
    } = header
    else {
        return Err(io::Error::other("recording must start with a header line"));
    };
    let theme = Theme::new(parse_depth(&depth), ascii).on_paper(light);
    let mut screen = Inline::with_theme(Vec::new(), theme.clone());
    screen.moves = moves;
    screen.set_width(width);
    if full {
        screen.go_full(height)?;
    } else if let Some(row) = cursor_row {
        screen.starts_at(row, height);
    }
    let mut present = Present::new(fields.into_fields(), theme.measure());
    present.now = || 0;
    present.replay_async_wrote = true;
    present.how.full = full;
    present.how.moves = moves;
    present.how.markdown = markdown;
    present.how.light = light;
    present.how.mouse = mouse;
    present.uses_key(keyed);
    present.cut_at = cut_at;
    present.draw = theme.draw(markdown);
    present.local.full = full;
    present.clock.mark(Cause::Input);
    let mut scene = Scene::default();
    scene.opened(&opening.into_opening());
    for note in notes {
        scene.note(&note);
    }
    Ok(ReplayHost {
        screen,
        present,
        scene,
        size: Size { width, height },
        busy: false,
        steps: Vec::new(),
        answered: 0,
    })
}

#[cfg(test)]
fn step_entry(host: &mut ReplayHost, entry: Entry) -> io::Result<()> {
    match entry {
        Entry::Header { .. } | Entry::Deadline { .. } => {}
        Entry::Views { views } => {
            let stood = (host.busy, host.scene.front().is_some());
            for rv in views {
                if let Some(view) = super::decode::to_view(&rv) {
                    host.scene.apply(host.present.heard_of(&view));
                }
            }
            host.busy = host.scene.working(AgentId::MAIN);
            host.present.clock.mark(Cause::Stream);
            let stands = (host.busy, host.scene.front().is_some());
            if (stands.0 && !stood.0) || (stands.1 && !stood.1) {
                host.present.clock.mark(Cause::Input);
            }
        }
        Entry::Starting { active } => {
            host.scene.starting = active;
            if !active {
                host.present.forget_turn();
            }
            host.present.clock.mark(Cause::Stream);
        }
        Entry::Paint {
            was_ms,
            now_ms,
            width,
            height,
        } => {
            host.size = Size { width, height };
            host.present.follow_turn(&mut host.scene, (was_ms, now_ms));
            let _ = host
                .present
                .paint(now_ms, &mut host.screen, &host.scene, host.size)?;
        }
        other => {
            if let Some(input) = entry_to_input(other) {
                let step = host
                    .present
                    .input(input, &mut host.screen, &host.scene, host.size)?;
                if matches!(step, crate::present::Step::Answer(_)) {
                    host.answered = host.answered.saturating_add(1);
                }
                if step != crate::present::Step::Continue {
                    host.steps.push(format!("{step:?}"));
                }
            }
        }
    }
    Ok(())
}

/// Replay a JSONL recording through `Scene`, `Present`, and `Inline` with no
/// clock and no environment reads.
#[cfg(test)]
pub fn replay(jsonl: &str) -> io::Result<Replayed> {
    let entries: Vec<Entry> = jsonl
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).map_err(io::Error::other))
        .collect::<io::Result<_>>()?;
    let mut iter = entries.into_iter();
    let header = iter
        .next()
        .ok_or_else(|| io::Error::other("empty recording"))?;
    let mut host = init_replay(header)?;
    for entry in iter {
        step_entry(&mut host, entry)?;
    }
    let final_draft = host.present.surface.typed().to_owned();
    let picker_mode = format!("{:?}", host.present.picker.mode);
    let raw = host.screen.finish()?;
    let frames = extract_sync_frames(&raw);
    Ok(Replayed {
        frames,
        raw,
        steps: host.steps,
        final_draft,
        picker_mode,
        answered: host.answered,
    })
}

#[cfg(test)]
fn entry_to_input(entry: Entry) -> Option<Input> {
    Some(match entry {
        Entry::Key {
            code,
            mods,
            came_ms,
            read_ms,
        } => {
            let code = code.to_code()?;
            let modifiers = KeyModifiers::from_bits_truncate(mods);
            Input::Terminal(RawEvent::Event {
                event: TermEvent::Key(KeyEvent::new(code, modifiers)),
                came_ms,
                read_ms,
            })
        }
        Entry::Paste {
            text,
            came_ms,
            read_ms,
        } => Input::Terminal(RawEvent::Event {
            event: TermEvent::Paste(text),
            came_ms,
            read_ms,
        }),
        Entry::Resize { width, height } => Input::Terminal(RawEvent::Event {
            event: TermEvent::Resize(width, height),
            came_ms: 0,
            read_ms: 0,
        }),
        Entry::Standstill { now_ms } => Input::Terminal(RawEvent::Standstill { now_ms }),
        Entry::Returned { now_ms } => Input::Terminal(RawEvent::Returned { now_ms }),
        Entry::Rows { found } => Input::File(Said::Rows(found.into_found())),
        Entry::Walked { files, complete } => Input::File(Said::Walked {
            files: Arc::new(files.into_iter().collect::<BTreeSet<_>>()),
            complete,
        }),
        Entry::Looked { name, files } => Input::File(Said::Looked { name, files }),
        Entry::Wrote {
            frame_n,
            now_ms,
            top,
            len,
        } => Input::Wrote {
            frame_n,
            now_ms,
            top,
            len,
        },
        Entry::Header { .. }
        | Entry::Views { .. }
        | Entry::Starting { .. }
        | Entry::Deadline { .. }
        | Entry::Paint { .. } => return None,
    })
}

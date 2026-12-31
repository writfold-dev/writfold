//! The line over the prompt while a turn runs, and the one that closes it
//! (#874):
//!
//! ```text
//! ✻ Thinking… (15m 20s · ↓ 30.6k tokens)
//!   Tip: /diff shows the work tree against HEAD
//! ```
//!
//! The time is measured by the edge, which passes it in. The tokens are the
//! output the provider has reported since the turn began, its agents'
//! included; until it reports one, none are named.
use crate::cells::{Room, fit, fit_line};
use crate::{
    line::{Line, Tone},
    live::tokens,
    scene::{BlockKind, Phase, Scene},
};
use std::collections::BTreeSet;
use writfold_harness::id::AgentId;

/// How long one shape of the glyph stays.
pub const BEAT_MS: u64 = 120;
const SHAPES: [char; 10] = ['·', '✢', '✳', '✶', '✻', '✽', '✻', '✶', '✳', '✢'];
/// The shape that stands still.
const STILL: char = '✻';

/// One is shown for a turn. Each names a command or a key that exists.
pub const TIPS: [&str; 13] = [
    "ESC stops the turn; what was done stays done",
    "^O opens the whole transcript, with every row of every result",
    "/diff shows the work tree against HEAD",
    "/usage opens what each agent of this session used",
    "/compact WORDS cuts the context and says what its summary should keep",
    "/model sets the model and its effort from the next request",
    "/effort sets how hard the model thinks, also while a turn runs",
    "/resume goes on with an earlier session of this work tree",
    "ESC×2 on an empty prompt goes back to before an earlier one",
    "S-TAB goes from asking before every change to asking to leave the sandbox",
    "/skills lists the declared skills, and ENTER loads one",
    "/kb find WORDS asks the KB without the model",
    "/status shows the sign-in, the rules in force and what is allowed",
];

/// Messages that wait, shown at most; the rest are counted.
const WAITING: usize = 3;

/// What the operator typed during the turn, dim, as it will stand in the
/// transcript, and the key that takes it back (#872, #1467).
pub fn waiting(
    texts: &[(String, Vec<writfold_harness::event::PasteBlock>)],
    room: Room,
) -> Vec<Line> {
    let mut rows: Vec<Line> = (texts.iter().take(WAITING))
        .map(|(text, blocks)| {
            let shown = crate::paste_view::waiting_text(text, blocks, room);
            let words = shown.split_whitespace().collect::<Vec<_>>().join(" ");
            Line::new(Tone::Dim, fit(&format!("❯ {words}"), room))
        })
        .collect();
    let more = match texts.len().saturating_sub(WAITING) {
        0 => String::new(),
        more => format!("+ {more} more · "),
    };
    if !texts.is_empty() {
        let hint = format!("  {more}queued: sent with the next request · ↑ takes it back");
        rows.push(Line::new(Tone::Faint, fit(&hint, room)));
    }
    rows
}

/// What stood when a turn began.
#[derive(Clone, Debug)]
pub struct Turn {
    began_ms: u64,
    /// How long requests waited for the operator, and since when one does.
    waited_ms: u64,
    asking: Option<u64>,
    /// Turns begun before it: picks the tip.
    number: usize,
    output: u64,
    blocks: usize,
}

/// `48s`, `15m 20s`, `2h 03m`.
pub fn lasted(ms: u64) -> String {
    let seconds = ms.div_euclid(1_000);
    let (minutes, rest) = (seconds.div_euclid(60), seconds.rem_euclid(60));
    match (minutes.div_euclid(60), minutes.rem_euclid(60)) {
        (0, 0) => format!("{rest}s"),
        (0, minutes) => format!("{minutes}m {rest:02}s"),
        (hours, minutes) => format!("{hours}h {minutes:02}m"),
    }
}

fn output(scene: &Scene) -> u64 {
    (scene.agents.iter())
        .filter_map(|row| row.spent.used.output)
        .fold(0, u64::saturating_add)
}

impl Turn {
    pub fn began(scene: &Scene, now_ms: u64, number: usize) -> Self {
        Turn {
            began_ms: now_ms,
            waited_ms: 0,
            asking: None,
            number,
            output: output(scene),
            blocks: scene.blocks.len(),
        }
    }

    /// Told of each tick: the time a request waits is not time at work.
    pub fn follow(&mut self, scene: &Scene, now_ms: u64) {
        match (self.asking, scene.asks.is_empty()) {
            (None, false) => self.asking = Some(now_ms),
            (Some(since), true) => {
                let waited = now_ms.saturating_sub(since);
                self.waited_ms = self.waited_ms.saturating_add(waited);
                self.asking = None;
            }
            (None, true) | (Some(_), false) => {}
        }
    }

    /// How long requests have waited by `now_ms`.
    fn waited(&self, now_ms: u64) -> u64 {
        let open = self.asking.map_or(0, |since| now_ms.saturating_sub(since));
        self.waited_ms.saturating_add(open)
    }

    fn facts(&self, scene: &Scene, now_ms: u64) -> (String, Option<String>) {
        let ran = now_ms.saturating_sub(self.began_ms);
        let time = lasted(ran.saturating_sub(self.waited(now_ms)));
        let used = output(scene).saturating_sub(self.output);
        (time, (used > 0).then(|| format!("↓ {}", tokens(used))))
    }

    /// Which picture of it `now_ms` is: a new one is due when this moves.
    pub fn beat(&self, now_ms: u64) -> u64 {
        now_ms.saturating_sub(self.began_ms).div_euclid(BEAT_MS)
    }

    /// When the next one is.
    pub fn next_beat(&self, now_ms: u64) -> u64 {
        let beats = self.beat(now_ms).saturating_add(1);
        self.began_ms.saturating_add(beats.saturating_mul(BEAT_MS))
    }

    /// The rows while it runs. With `still` the glyph does not move.
    pub fn rows(
        &self,
        scene: &Scene,
        now_ms: u64,
        (still, tips): (bool, bool),
        room: Room,
    ) -> Vec<Line> {
        let shape = usize::try_from(self.beat(now_ms))
            .ok()
            .and_then(|beat| SHAPES.get(beat.rem_euclid(SHAPES.len())).copied());
        let glyph = shape.filter(|_| !still).unwrap_or(STILL);
        let word = match scene.phase() {
            Phase::Starting => "Starting",
            Phase::Asking => "Waiting for you",
            Phase::Running => "Working",
            Phase::Writing => "Writing",
            Phase::Thinking => "Thinking",
        };
        let (time, used) = self.facts(scene, now_ms);
        let used = used.map(|used| format!(" · {used}")).unwrap_or_default();
        let mut line = Line::new(Tone::Accent, format!("{glyph} {word}…"));
        line.push(Tone::Dim, &format!(" ({time}{used})"));
        let mut rows = vec![fit_line(line, room)];
        let tip = TIPS
            .get(self.number.rem_euclid(TIPS.len()))
            .filter(|_| tips);
        if let Some(tip) = tip {
            rows.push(Line::new(Tone::Dim, fit(&format!("  Tip: {tip}"), room)));
        }
        rows
    }

    /// The words that close it: how it ended and how long it took, how long
    /// it waited for the operator, its calls, the files its edits changed
    /// and its tokens. What there was none of is not named.
    pub fn closed(&self, scene: &Scene, now_ms: u64) -> String {
        let (time, used) = self.facts(scene, now_ms);
        let since = || scene.blocks.iter().skip(self.blocks);
        let calls = since()
            .filter(|block| block.kind == BlockKind::Call)
            .count();
        let files: BTreeSet<&str> = since()
            .filter(|block| block.kind == BlockKind::Call && !block.failed)
            .filter(|block| block.head.starts_with("Edit("))
            .map(|block| block.head.as_str())
            .collect();
        let count = |n: usize, what: &str| {
            let s = if n == 1 { "" } else { "s" };
            (n > 0).then(|| format!("{n} {what}{s}"))
        };
        let more = [
            count(calls, "call"),
            count(files.len(), "file").map(|n| format!("{n} edited")),
            used,
        ];
        let main = scene.agents.iter().find(|row| row.agent == AgentId::MAIN);
        let how = main.and_then(|row| row.ended);
        let broke = main.is_some_and(|row| row.status == "failed");
        let (mut out, facts) = crate::closing::begins(how, broke, &time);
        // Only the goal stood in the way: its own words, and what goes on.
        let open = how == Some(writfold_harness::turn::Ended::Unsettled)
            && scene.goal().is_some()
            && scene.owes(AgentId::MAIN).is_none();
        if open {
            out = format!("{} after {time}", crate::closing::GOAL);
        }
        if let Some(allowance) = scene.out_of_requests {
            out = match scene.goal().is_some() {
                true => crate::closing::goal_out_of_requests(allowance),
                false => crate::closing::out_of_requests(allowance),
            };
            out.push_str(&format!(" · after {time}"));
        }
        if !facts {
            return out;
        }
        let waited = self.waited(now_ms);
        if waited >= 1_000 {
            out.push_str(&format!(" · waited {} for you", lasted(waited)));
        }
        for fact in more.into_iter().flatten() {
            out.push_str(" · ");
            out.push_str(&fact);
        }
        if open {
            out.push_str(" · a prompt goes on");
        }
        out
    }
}

#[cfg(test)]
mod tests;

//! A recorded session: view events and picker keys in, rows out.
//!
//! A frame is a pure function of the view events so far, the log of keys,
//! the terminal's size and the theme (#557). [`Session`] plays a tape of
//! those and gives the rows the operator would see; [`render`] writes them
//! as text with their tones and fills, so a golden file shows a changed
//! glyph, tone or gutter as a row diff. Nothing here reads a clock, the
//! environment or a terminal.
use crate::cells::Room;
use crate::{
    decide::{self, Reply},
    glyph,
    keyboard::{Front, Keyboard, Press},
    line::{Fill, Line, Tone},
    live::Composer,
    openview,
    picker::{self, Item, Key, Mode, Picker},
    rows,
    scene::Scene,
    status::{self, Fields, Held, News, OpenRows},
    transcript,
};
use writfold_harness::event::View;

/// One thing that happened: the engine showed something, or the operator
/// pressed a picker key.
#[derive(Clone, Debug)]
pub enum Step {
    View(View),
    Key(Key),
    /// The first rows of a session (#913).
    Opened(crate::scene::Opening),
    /// A key of the decision box (#551), at the time the last
    /// [`Step::Frame`] gave: a box that waits takes it not at all.
    Ask(decide::Key),
    /// `ctrl+g`: the box takes the keyboard, or gives it back.
    Toggle,
    /// A frame was painted at this time, in milliseconds.
    Frame(u64),
    /// The terminal shows no colour.
    NoColour,
    /// The prompt holds a draft.
    Drafting,
}

/// Every character is one cell: a tape is laid out the same everywhere.
pub fn cells(_: char) -> usize {
    1
}

/// Every character is as many cells as it is written in ASCII: a tape
/// laid out for a terminal without UTF-8 (#561).
pub fn ascii_cells(letter: char) -> usize {
    glyph::mapped_cells(letter).unwrap_or(1)
}

/// The rows of the transcript's live part the golden frames allow.
pub const LIVE_ROWS: usize = 12;

/// A session being played.
#[derive(Debug, Default)]
pub struct Session {
    pub scene: Scene,
    pub composer: Composer,
    pub picker: Picker,
    /// The decision box, while a request waits.
    pub boxed: Option<decide::Box>,
    /// Who has the keyboard, and the last frame's time.
    pub keys: Keyboard,
    pub now: u64,
    /// The prompt holds a draft when a box opens.
    pub drafting: bool,
    /// No colour: a box brackets its open tab.
    pub bare: bool,
    /// Every answer the box gave, in order.
    pub replies: Vec<Reply>,
    /// The terminal's room, once known: a box lays out its command by it.
    pub room: Option<Room>,
    /// Everything committed so far, in order.
    pub scrollback: Vec<Line>,
}

/// What the operator sees after a tape.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shown {
    pub scrollback: Vec<Line>,
    /// The live transcript rows, then the agent rows.
    pub live: Vec<Line>,
    /// The decision box's rows, while one is open.
    pub boxed: Option<Vec<Line>>,
    /// What the box answered, one line each.
    pub replies: Vec<Line>,
    /// The opened agent's transcript, while one is open.
    pub opened: Option<Vec<Line>>,
    /// The pager's rows: every row of every agent.
    pub pager: Vec<Line>,
}

impl Session {
    pub fn step(&mut self, step: &Step) {
        match step {
            Step::View(view) => {
                self.scene.apply(view);
                self.sync_box();
            }
            Step::Opened(with) => self.scene.opened(with),
            Step::NoColour => self.bare = true,
            Step::Drafting => {
                self.drafting = true;
                self.keys.prompt(true, false);
            }
            Step::Toggle => {
                self.keys.press(Press {
                    from: self.now,
                    to: self.now,
                    toggles: true,
                    enter: false,
                    over: false,
                });
                self.arm();
            }
            Step::Frame(ms) => {
                self.scene.clock(*ms);
                self.now = *ms;
                self.open_box();
                if let Some(boxed) = self.boxed.as_mut() {
                    boxed.tick(*ms, true);
                    let turn = boxed.opened();
                    self.keys.shows(Front { nth: 0, turn }, None, *ms);
                }
                self.arm();
                self.lay();
            }
            Step::Ask(key) => {
                if let Some(boxed) = self.boxed.as_mut() {
                    self.replies
                        .extend(boxed.key(key.clone(), &self.scene.asks));
                }
                self.arm();
                self.lay();
            }
            Step::Key(key) => {
                let roster = self.roster();
                self.picker.key(*key, &roster);
            }
        }
        let roster = self.roster();
        self.picker.settle(&roster);
    }

    /// The box has the keyboard while its question is the one that took it.
    fn arm(&mut self) {
        let holder = self.keys.holder(self.now);
        if let Some(boxed) = self.boxed.as_mut() {
            boxed.arm(holder.is_some_and(|front| front.turn == boxed.opened()));
        }
    }

    /// An open box follows the queue.
    fn sync_box(&mut self) {
        match self.boxed.as_mut() {
            _ if self.scene.asks.is_empty() => self.boxed = None,
            Some(boxed) => boxed.sync(&self.scene.asks),
            None => {}
        }
        self.lay();
    }

    /// A box opens at the frame that first shows it, on all that wait.
    fn open_box(&mut self) {
        if self.boxed.is_none() && !self.scene.asks.is_empty() {
            let mut boxed = decide::Box::new(&self.scene.asks, self.drafting);
            boxed.bare = self.bare;
            self.boxed = Some(boxed);
        }
        self.lay();
    }

    fn lay(&mut self) {
        if let (Some(boxed), Some(room)) = (self.boxed.as_mut(), self.room) {
            boxed.laid(&self.scene.asks, room);
        }
    }

    fn box_lines(&self, room: Room) -> Option<Vec<Line>> {
        let boxed = self.boxed.as_ref()?;
        let name = |agent| self.scene.name(agent);
        Some(boxed.paint(&self.scene.asks, &name, room).lines)
    }

    fn roster(&self) -> Vec<Item> {
        picker::items(&self.scene)
    }

    /// Paint a frame: rows that settled go to the scrollback once, the
    /// rest is the live region.
    pub fn frame(&mut self, room: Room) -> Vec<Line> {
        let agents = rows::rows_with(&self.scene, room, self.focus(), 24).0;
        let left = LIVE_ROWS.saturating_sub(agents.len()).max(1);
        let frame = self.composer.compose(&self.scene, room, left);
        self.scrollback.extend(frame.commit);
        let mut live = frame.live;
        live.extend(agents);
        live
    }

    fn focus(&self) -> Option<Item> {
        self.picker.focus.filter(|_| self.picker.mode == Mode::List)
    }

    /// An opened agent's or task's screen: the breadcrumb, its transcript,
    /// then the status box and the rows (the prompt is the app's).
    fn open_screen(&self, item: Item, room: Room) -> Vec<Line> {
        let (crumb, body) = match item {
            Item::Agent(agent) => (
                openview::crumb(&self.scene, agent, room),
                transcript::transcript(&self.scene, room, Some(agent)),
            ),
            Item::Task(id) => (openview::task_crumb(&self.scene, id, room), Vec::new()),
        };
        let rows_count = body.len();
        let mut out = vec![crumb];
        out.extend(body);
        let fields = Fields {
            news: News {
                opened: Some(OpenRows {
                    from: 1.min(rows_count),
                    end: rows_count,
                    total: rows_count,
                    following: true,
                }),
                ..News::default()
            },
            ..Fields::default()
        };
        out.extend(status::lines(&fields, Held::Open, None, room, 40));
        out.extend(rows::rows_with(&self.scene, room, Some(item), 40).0);
        out
    }

    /// Everything shown, with one frame painted now.
    pub fn shown(&mut self, room: Room) -> Shown {
        let live = self.frame(room);
        let opened = (self.picker.focus.filter(|_| self.picker.mode == Mode::Open))
            .map(|item| self.open_screen(item, room));
        let boxed = self.box_lines(room);
        let replies = (self.replies.iter())
            .map(|r| {
                Line::new(
                    Tone::Plain,
                    format!(
                        "request {}: {:?}, {} words, said {:?}, chose {:?}",
                        r.request.0, r.answer, r.words, r.said, r.choice
                    ),
                )
            })
            .collect();
        Shown {
            scrollback: self.scrollback.clone(),
            live,
            boxed,
            replies,
            opened,
            pager: transcript::transcript(&self.scene, room, None),
        }
    }
}

/// Play a tape from fresh state and paint once at the end.
pub fn play(tape: &[Step], room: Room) -> Shown {
    let mut session = Session {
        room: Some(room),
        ..Session::default()
    };
    tape.iter().for_each(|step| session.step(step));
    session.shown(room)
}

fn tone_letter(tone: Tone) -> char {
    match tone {
        Tone::Plain => ' ',
        Tone::Dim => 'd',
        Tone::Faint => 'f',
        Tone::Accent => 'a',
        Tone::Good => 'g',
        Tone::Bad => 'b',
        Tone::Warn => 'w',
        Tone::Host => 'h',
        Tone::Amber => 'm',
        Tone::Heat1 => '1',
        Tone::Heat2 => '2',
        Tone::Heat3 => '3',
        Tone::Strong => 'S',
        Tone::Code => 'c',
        Tone::Subhead => 's',
        Tone::Slant => 'i',
        Tone::TabOpen => 'O',
        Tone::TabDanger => 'D',
        Tone::TabWait => 'W',
        Tone::TabYes => 'Y',
        Tone::TabNo => 'N',
        Tone::ModeOpen => 'M',
        Tone::SynText => 'x',
        Tone::SynComment => 'C',
        Tone::SynKeyword => 'K',
        Tone::SynFunction => 'U',
        Tone::SynVariable => 'V',
        Tone::SynString => 'Q',
        Tone::SynNumber => 'I',
        Tone::SynType => 'T',
    }
}

fn fill_letter(fill: Fill) -> char {
    match fill {
        Fill::None => ' ',
        Fill::Band => 'B',
        Fill::Added => '+',
        Fill::Removed => '-',
        Fill::Focus => 'F',
    }
}

/// One row as text: a fill letter and `|`, then the text; then, when any
/// of it is not plain, a second row of tone letters under each character
/// (`d` dim, `f` faint, `a` accent, `g` good, `b` bad, `w` warn, `h` host,
/// `m` amber, `1` `2` `3` the heat of a day, `S` strong, `c` code, `s` subhead, `i` slant;
/// a tab's `O` open, `W` waiting, `Y` yes, `N` no; code's `x` rest, `C`
/// comment, `K` keyword, `U` function, `V` parameter, `Q` string, `I`
/// number, `T` type).
fn row(out: &mut String, line: &Line, ascii: bool) {
    let mut text = String::new();
    let mut tones = String::new();
    // The painter's net would replace it: a golden frame says so.
    if line.text.contains(crate::inert::acts) {
        out.push_str("!! the next row holds what a terminal acts on\n");
    }
    for (tone, part) in line.runs() {
        let part = &*crate::tab::shown(part);
        for letter in part.chars() {
            let plain = if ascii {
                glyph::plain_str(letter)
            } else {
                None
            };
            match plain {
                Some(plain) => {
                    text.push_str(plain);
                    tones.extend(plain.chars().map(|_| tone_letter(tone)));
                }
                None => {
                    text.push(letter);
                    tones.push(tone_letter(tone));
                }
            }
        }
    }
    out.push(fill_letter(line.fill));
    out.push('|');
    out.push_str(&text);
    out.push('\n');
    let tones = tones.trim_end();
    if !tones.is_empty() {
        out.push_str(" :");
        out.push_str(tones);
        out.push('\n');
    }
}

fn section(out: &mut String, name: &str, lines: &[Line], ascii: bool) {
    out.push_str(&format!("== {name} ({} rows)\n", lines.len()));
    lines.iter().for_each(|line| row(out, line, ascii));
}

/// Rows as text, as in a golden file, under a title.
pub fn render_lines(title: &str, lines: &[Line], ascii: bool) -> String {
    let mut out = String::new();
    section(&mut out, title, lines, ascii);
    out
}

/// What a golden file holds for one tape at one size: the rows of every
/// part of the screen, as text.
pub fn render(shown: &Shown, ascii: bool) -> String {
    let mut out = String::new();
    section(&mut out, "scrollback", &shown.scrollback, ascii);
    section(&mut out, "live", &shown.live, ascii);
    if let Some(boxed) = &shown.boxed {
        section(&mut out, "box", boxed, ascii);
    }
    if !shown.replies.is_empty() {
        section(&mut out, "replies", &shown.replies, ascii);
    }
    if let Some(opened) = &shown.opened {
        section(&mut out, "opened", opened, ascii);
    }
    section(&mut out, "pager", &shown.pager, ascii);
    out
}

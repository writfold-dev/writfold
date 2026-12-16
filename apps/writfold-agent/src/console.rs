use crate::{
    Project, Query, Reading,
    editor::{self, Draft},
    view,
};
use ratatui::crossterm::{
    ExecutableCommand,
    event::{
        self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEventKind,
        KeyModifiers,
    },
};
use std::{
    io,
    sync::{
        atomic::Ordering,
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
    thread,
    time::Duration,
};

pub struct Console {
    pub draft: Draft,
    pub title: String,
    pub reading: Option<Reading>,
    pub notice: &'static str,
    pub run: String,
    pub scroll: usize,
    pub last: usize,
    pub page: usize,
    requests: SyncSender<Query>,
}

impl Console {
    fn submit(&mut self) -> io::Result<bool> {
        let text = self.draft.text().trim();
        if text == "/quit" {
            return Ok(false);
        }
        if self.reading.is_none() {
            self.notice = "Busy · draft kept · Enter to retry";
        } else if let Some(query) = Query::parse(text) {
            self.requests
                .send(query)
                .map_err(|error| io::Error::other(format!("Core reader stopped: {error}")))?;
            self.title = text.replace('\n', " ");
            self.reading = None;
            self.scroll = 0;
            self.draft = Draft::default();
            self.notice = "";
        } else {
            self.notice = "Use /packet /plan /gates /find TEXT /profile NAME /quit";
        }
        Ok(true)
    }

    fn handle(&mut self, event: Event) -> io::Result<bool> {
        let edited = match event {
            Event::Paste(text) => self.draft.insert(&text),
            Event::Key(key) if key.kind != KeyEventKind::Release => match key.code {
                KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                    return Ok(false);
                }
                KeyCode::Enter if key.modifiers.is_empty() => return self.submit(),
                KeyCode::PageDown | KeyCode::PageUp => {
                    self.scroll = if key.code == KeyCode::PageDown {
                        self.scroll.saturating_add(self.page).min(self.last)
                    } else {
                        self.scroll.saturating_sub(self.page)
                    };
                    return Ok(true);
                }
                _ => self.draft.key(key),
            },
            _ => return Ok(true),
        };
        self.notice = if edited {
            ""
        } else {
            "Draft limit: 8192 bytes · input not inserted"
        };
        Ok(true)
    }

    fn drive(
        &mut self,
        terminal: &mut ratatui::DefaultTerminal,
        replies: Receiver<Reading>,
    ) -> io::Result<()> {
        let mut dirty = true;
        loop {
            match replies.try_recv() {
                Ok(reading) => {
                    self.reading = Some(reading);
                    dirty = true;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    return Err(io::Error::other("Core reader stopped"));
                }
            }
            if dirty {
                terminal.draw(|frame| view::paint(frame, self))?;
                dirty = false;
            }
            if event::poll(Duration::from_millis(16))? {
                for _ in 0..64 {
                    if !self.handle(event::read()?)? {
                        return Ok(());
                    }
                    dirty = true;
                    if !event::poll(Duration::ZERO)? {
                        break;
                    }
                }
            }
        }
    }
}

fn interact(
    project: &Project,
    requests: SyncSender<Query>,
    replies: Receiver<Reading>,
) -> io::Result<()> {
    let mut terminal = ratatui::try_init()?;
    io::stdout().execute(EnableBracketedPaste)?;
    requests
        .send(Query::Packet)
        .map_err(|error| io::Error::other(format!("Core reader unavailable: {error}")))?;
    Console {
        draft: Draft::default(),
        title: "/packet".into(),
        reading: None,
        notice: "",
        run: editor::clean(&project.run).replace('\n', " "),
        scroll: 0,
        last: 0,
        page: 0,
        requests,
    }
    .drive(&mut terminal, replies)
}

pub fn run(project: Project) -> io::Result<()> {
    thread::scope(|scope| {
        let (tx, rx) = mpsc::sync_channel(1);
        let (send, recv) = mpsc::sync_channel(1);
        let reader = &project;
        scope.spawn(move || {
            for query in rx {
                if send.send(reader.read(query)).is_err() {
                    break;
                }
            }
        });
        let result = interact(&project, tx, recv);
        writfold_kb::workspace::CANCELLED.store(true, Ordering::Relaxed);
        let paste = io::stdout().execute(DisableBracketedPaste).map(|_| ());
        let restore = ratatui::try_restore();
        result.and(paste).and(restore)
    })
}

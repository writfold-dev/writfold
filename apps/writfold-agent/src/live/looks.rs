//! `/diff` and `/kb` on the loop's side: each is read on a thread and shown
//! when it is there. A short answer of the KB is a block, everything else
//! is the pager.
use crate::{
    inline::Inline,
    look::{self, Sheet},
    present::{Present, Size},
    tools::Kb,
    wake::{Bell, Post, channel},
};
use std::io::{self, Write};
use std::path::Path;
use std::sync::mpsc::Receiver;
use writfold_harness_view::{
    clock::Cause,
    scene::{Fact, Scene},
};

/// The most rows of the KB's answer that are printed as a block.
const BLOCK: usize = 12;

pub struct Looks {
    to: Post<Result<Sheet, String>>,
    from: Receiver<Result<Sheet, String>>,
}

impl Looks {
    pub fn new(wake: &Bell) -> Self {
        let (to, from) = channel(wake);
        Looks { to, from }
    }

    fn read(&self, look: impl FnOnce() -> Result<Sheet, String> + Send + 'static) {
        let to = self.to.clone();
        writfold_runtime::threads::spawn(move || {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a closed channel means the session was left, and there is no one left to tell"
            )]
            let _ = to.send(look());
        });
    }

    pub fn diff(&self, cwd: &Path) {
        let cwd = cwd.to_owned();
        self.read(move || look::diff(&cwd));
    }

    pub fn kb(&self, tool: &Kb, line: String) {
        let tool = tool.clone();
        self.read(move || look::kb(&tool, &line));
    }

    /// Show what has been read. While the pager is open an answer waits.
    pub fn poll<W: Write>(
        &self,
        (present, scene): (&mut Present, &mut Scene),
        screen: &mut Inline<W>,
        size: Size,
    ) -> io::Result<()> {
        // All that waits is taken: one wake may stand for two answers.
        while !present.paging()
            && let Ok(found) = self.from.try_recv()
        {
            shown(found, (present, scene), screen, size)?;
        }
        Ok(())
    }
}

fn shown<W: Write>(
    found: Result<Sheet, String>,
    (present, scene): (&mut Present, &mut Scene),
    screen: &mut Inline<W>,
    size: Size,
) -> io::Result<()> {
    present.clock.mark(Cause::Input);
    match found {
        Err(why) => present.say(why),
        Ok(page) if page.name == "kb" && page.rows.len() <= BLOCK => {
            let fact = |text: &String| Fact {
                text: writfold_harness_view::decide::escape(text),
                ..Fact::default()
            };
            let title = format!("kb {}", page.title);
            scene.report(&title, page.rows.iter().map(fact).collect());
        }
        Ok(page) => present.read(page, screen, scene, size)?,
    }
    Ok(())
}

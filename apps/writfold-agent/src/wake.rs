//! What wakes the interface's loop (#1793, `spec/HarnessWake.tla`). A source
//! puts its item first and wakes second; the loop takes the wake first and
//! then looks at every channel, taking all that waits in each. So two wakes
//! may become one, and none is lost.
use std::sync::{
    Arc, OnceLock,
    mpsc::{self, Receiver, SendError, Sender},
};

type Call = Box<dyn Fn() + Send + Sync>;

/// A word to the loop. One that no loop was given yet says nothing: a loop
/// looks at everything before it first sleeps.
#[derive(Clone, Default)]
pub struct Bell(Arc<OnceLock<Call>>);

impl std::fmt::Debug for Bell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Bell")
    }
}

impl Bell {
    /// Who is woken; the first one stays.
    pub fn calls(&self, call: impl Fn() + Send + Sync + 'static) {
        if self.0.set(Box::new(call)).is_err() {}
    }

    pub fn wake(&self) {
        if let Some(call) = self.0.get() {
            call();
        }
    }
}

/// The sending end of a channel that the loop looks at.
pub struct Post<T> {
    /// Taken when the end is dropped, so that the wake comes after it.
    to: Option<Sender<T>>,
    wake: Bell,
}

impl<T> Clone for Post<T> {
    fn clone(&self) -> Self {
        Post {
            to: self.to.clone(),
            wake: self.wake.clone(),
        }
    }
}

impl<T> Post<T> {
    /// The item comes back when the loop has gone.
    pub fn send(&self, item: T) -> Result<(), SendError<T>> {
        match &self.to {
            Some(to) => to.send(item)?,
            None => return Err(SendError(item)),
        }
        self.wake.wake();
        Ok(())
    }
}

impl<T> Drop for Post<T> {
    /// A thread that ended with no answer is an answer too.
    fn drop(&mut self) {
        drop(self.to.take());
        self.wake.wake();
    }
}

/// A channel to the loop. Every source has one of these, so that none can
/// send and forget to wake.
pub fn channel<T>(wake: &Bell) -> (Post<T>, Receiver<T>) {
    let (to, from) = mpsc::channel();
    let post = Post {
        to: Some(to),
        wake: wake.clone(),
    };
    (post, from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// At the wake the item is there, and so is the end of its sender.
    #[test]
    fn an_item_is_there_when_the_loop_is_woken() {
        let wake = Bell::default();
        let (post, from) = channel::<u8>(&wake);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (saw, from) = (seen.clone(), Mutex::new(from));
        wake.calls(move || {
            if let (Ok(mut saw), Ok(from)) = (saw.lock(), from.lock()) {
                saw.push(from.try_recv());
            }
        });
        assert!(post.send(7).is_ok());
        drop(post);
        let gone = Err(mpsc::TryRecvError::Disconnected);
        assert_eq!(seen.lock().ok().as_deref(), Some(&vec![Ok(7), gone]));
    }

    /// The shipped text of each file that has a part in the interface's
    /// loop, by its name under `src`.
    fn sources() -> std::io::Result<Vec<(String, String)>> {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut folders = ["live", "present", "usage"]
            .map(|name| src.join(name))
            .to_vec();
        let mut files = ["live.rs", "present.rs", "colours.rs", "clipboard.rs"]
            .map(|name| src.join(name))
            .to_vec();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder)? {
                let path = entry?.path();
                match path.is_dir() {
                    true => folders.push(path),
                    false => files.push(path),
                }
            }
        }
        let mut sources = Vec::new();
        for file in files {
            let name = file.strip_prefix(&src).unwrap_or(&file);
            let name = name.display().to_string();
            let text = std::fs::read_to_string(&file)?;
            let shipped = text.split("#[cfg(test)]").next().unwrap_or_default();
            // `live/hear/answers.rs` is `#[cfg(test)] mod answers` in `live/hear.rs`.
            if !name.contains("tests") && name != "live/hear/answers.rs" {
                sources.push((name, shipped.to_owned()));
            }
        }
        sources.sort();
        Ok(sources)
    }

    /// An answer to the loop comes through [`channel`]: a plain one wakes
    /// nobody. A file that has plain ones asks a thread by them, or waits for
    /// one off the loop, and is named here with their number.
    #[test]
    fn a_plain_channel_is_only_where_the_loop_takes_nothing() -> std::io::Result<()> {
        let mut found = Vec::new();
        for (name, text) in sources()? {
            let whole = text.matches("mpsc::channel").count();
            let short = |line: &str| line.contains("sync::mpsc") && line.contains("channel");
            let calls = ["= channel()", "= channel::<"].map(|call| text.matches(call).count());
            let short = text.lines().any(short).then_some(calls);
            let plain = short
                .into_iter()
                .flatten()
                .fold(whole, usize::saturating_add);
            if plain > 0 {
                found.push((name, plain));
            }
        }
        let found: Vec<_> = found.iter().map(|(name, n)| (name.as_str(), *n)).collect();
        let known = [
            ("clipboard.rs", 2),
            ("colours.rs", 1),
            ("live.rs", 2),
            ("live/reports/held.rs", 1),
            ("live/signin.rs", 1),
            ("live/tree.rs", 2),
            ("usage/codex.rs", 1),
        ];
        assert_eq!(found, known);
        Ok(())
    }

    /// And what it wakes is the loop: a [`Bell`] made on the spot wakes
    /// nobody.
    #[test]
    fn a_source_is_given_the_loops_own_wake() -> std::io::Result<()> {
        let mut found = Vec::new();
        for (name, text) in sources()? {
            for own in ["Bell::default()", "&Default::default()"] {
                for _ in text.matches(own) {
                    found.push((name.clone(), own));
                }
            }
        }
        let known = [("live/play.rs", "Bell::default()")];
        let found: Vec<_> = found
            .iter()
            .map(|(name, own)| (name.as_str(), *own))
            .collect();
        assert_eq!(found, known);
        Ok(())
    }
}

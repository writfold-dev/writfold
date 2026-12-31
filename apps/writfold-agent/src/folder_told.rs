//! The names in a folder that other processes write: a run's `plan/`, the
//! report drafts. A scoped Tokio blocking task sleeps in `poll` over Linux
//! inotify (falling back to a 1 s interval where inotify is unavailable) until
//! the names change or [`Watcher`] drops (#1895).
use crate::{runtime::Scope, wake::Post};
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use rustix::io::Errno;
use std::{ffi::OsString, fs::read_dir, os::fd::OwnedFd, path::Path, time::Duration};

/// How often a folder is listed whose changes nobody tells: one a second
/// where the system cannot say, and rarely beside that where it can, for a
/// file system may be shared with another machine.
const UNTOLD_S: i64 = 1;
const TOLD_S: i64 = 30;

/// The names in a folder, in order.
fn names(folder: &Path) -> Vec<OsString> {
    let entries = read_dir(folder).into_iter().flatten();
    let mut names: Vec<_> = entries.filter_map(|e| Some(e.ok()?.file_name())).collect();
    names.sort();
    names
}

/// What the system says of a change in the folder or the one it is in.
#[cfg(target_os = "linux")]
mod told {
    use rustix::fs::inotify::{CreateFlags, WatchFlags, add_watch, init};
    use std::{os::fd::OwnedFd, path::Path};

    pub fn new() -> Option<OwnedFd> {
        init(CreateFlags::CLOEXEC | CreateFlags::NONBLOCK).ok()
    }

    /// Both, for the folder may not be there yet: whether the outer one is
    /// watched. Asked again it changes nothing.
    pub fn watch(told: &OwnedFd, folder: &Path) -> bool {
        let what = WatchFlags::CREATE | WatchFlags::DELETE | WatchFlags::MOVE;
        let Some(nearest) = folder.ancestors().skip(1).find(|dir| dir.exists()) else {
            return false;
        };
        let there = add_watch(told, nearest, what).is_ok();
        there && (add_watch(told, folder, what).is_ok() || !folder.exists())
    }

    pub fn drain(told: &OwnedFd) {
        let mut said = [0; 4096];
        while rustix::io::read(told, &mut said).is_ok_and(|n| n > 0) {}
    }
}

#[cfg(not(target_os = "linux"))]
mod told {
    use std::{os::fd::OwnedFd, path::Path};

    pub fn new() -> Option<OwnedFd> {
        None
    }

    pub fn watch(_: &OwnedFd, _: &Path) -> bool {
        false
    }

    pub fn drain(_: &OwnedFd) {}
}

/// Active folder watch handle; dropping it closes the stop pipe first so
/// `poll` wakes immediately, then joins the scoped Tokio task.
pub(crate) struct Watcher {
    _stop: OwnedFd,
    _scope: Scope,
}

/// Say it each time the names in `folder` change, until the returned
/// [`Watcher`] is dropped.
pub(crate) fn follow(folder: &Path, moved: Post<()>) -> Option<Watcher> {
    let (stopped, stop) = rustix::pipe::pipe().ok()?;
    let folder = folder.to_owned();
    let scope = Scope::new();
    let spawned = scope.spawn_blocking(move || {
        let told = told::new();
        // Watched first, then listed: a change between the two is told.
        let mut watched = told.as_ref().is_some_and(|told| told::watch(told, &folder));
        let mut was = names(&folder);
        loop {
            let mut fds = vec![PollFd::new(&stopped, PollFlags::empty())];
            fds.extend(told.iter().map(|told| PollFd::new(told, PollFlags::IN)));
            let most = Timespec {
                tv_sec: if watched { TOLD_S } else { UNTOLD_S },
                tv_nsec: 0,
            };
            if let Err(why) = poll(&mut fds, Some(&most))
                && why != Errno::INTR
            {
                std::thread::sleep(Duration::from_secs(1));
            }
            if fds.first().is_none_or(|stop| !stop.revents().is_empty()) {
                return;
            }
            if let Some(told) = &told {
                told::drain(told);
                watched = told::watch(told, &folder);
            }
            let now = names(&folder);
            if now != was && moved.send(()).is_err() {
                return;
            }
            was = now;
        }
    });
    spawned.then_some(Watcher {
        _stop: stop,
        _scope: scope,
    })
}

#[cfg(test)]
mod tests;

//! Live background task process manager (#989): runs each background
//! command in its own process group (`writfold_runtime::process::group`) with
//! a `Watcher` (so even `SIGKILL` of the harness cleans up the process group),
//! streams bounded output into memory and a private file (`task:N`), wakes
//! waiters on new lines or exit, and terminates every process group on stop
//! or `Drop` so no process outlives the session.
use std::collections::BTreeMap;
use std::fmt;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};
use writfold_core::native::task::{How, Kind as TaskKind, State, Stopper, Task};
use writfold_harness::event::{Event, TaskEvent};
use writfold_harness::id::AgentId;
use writfold_runtime::process::Watcher;
use writfold_runtime::process::group::{self, GRACE};

/// Bounded output retained in memory per background task (2 MiB).
const MOST_BYTES: usize = 2 * 1024 * 1024;
/// Maximum bytes returned by one incremental `task read` / `task wait`.
const READ_LIMIT: usize = 64 * 1024;

/// Callback used to deliver [`TaskEvent`] updates to the session worker loop.
pub type Sink = Arc<dyn Fn(Event) + Send + Sync>;

/// Snapshot of a task's kept bytes and Core [`Task`] state for `read task:N`.
pub struct Snapshot {
    pub task: Task,
    pub bytes: Vec<u8>,
}

struct LiveTask {
    task: Task,
    command: String,
    why: String,
    group_pid: Option<writfold_runtime::process::Pid>,
    _watcher: Option<Watcher>,
    bytes: Vec<u8>,
    truncated: bool,
    read_cursor: usize,
    lines: u64,
    last_line: String,
    file: Option<PathBuf>,
    limit: Duration,
}

#[derive(Default)]
struct Inner {
    next_id: u64,
    tasks: BTreeMap<u64, LiveTask>,
    handles: Vec<thread::JoinHandle<()>>,
    sink: Option<Sink>,
    dir: Option<PathBuf>,
}

/// Shared handle to all background tasks of one session.
#[derive(Clone, Default)]
pub struct TaskManager {
    inner: Arc<(Mutex<Inner>, Condvar)>,
}

impl fmt::Debug for TaskManager {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TaskManager").finish()
    }
}

impl TaskManager {
    pub fn in_dir(dir: Option<PathBuf>) -> Self {
        let mgr = TaskManager::default();
        mgr.lock().dir = dir;
        mgr
    }

    /// Attach the worker event sink so task output/end events reach `Engine`.
    pub fn set_sink(&self, sink: Sink) {
        self.lock().sink = Some(sink);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn emit(&self, ev: TaskEvent) {
        let sink = self.lock().sink.clone();
        if let Some(sink) = sink {
            sink(Event::Task(ev));
        }
    }

    /// Launch a background command in its own process group and return its ID.
    pub fn spawn(
        &self,
        owner: AgentId,
        mut cmd: Command,
        (command, why): (String, String),
        (marked, attended, hours): (bool, bool, u64),
    ) -> Result<u64, String> {
        cmd.stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let (child, group_pid, watcher) = group::spawn_group(&mut cmd)
            .map_err(|e| format!("failed to start background task: {e}"))?;
        let (id, file) = {
            let mut g = self.lock();
            g.next_id = g.next_id.saturating_add(1);
            let id = g.next_id;
            let file = g.dir.as_ref().map(|d| d.join(format!("task-{id}.log")));
            g.tasks.insert(
                id,
                LiveTask {
                    task: Task {
                        id,
                        owner: u64::from(owner.0),
                        kind: TaskKind::Task,
                        state: State::Running,
                        told: false,
                        marked,
                        attended,
                    },
                    command: command.clone(),
                    why: why.clone(),
                    group_pid: Some(group_pid),
                    _watcher: Some(watcher),
                    bytes: Vec::new(),
                    truncated: false,
                    read_cursor: 0,
                    lines: 0,
                    last_line: String::new(),
                    file: file.clone(),
                    limit: Duration::from_secs(hours.saturating_mul(3600).max(1)),
                },
            );
            (id, file)
        };
        self.emit(TaskEvent::Start {
            id,
            owner,
            command,
            why,
            marked,
            attended,
            started_ms: now_ms(),
        });
        let mgr = self.clone();
        match thread::Builder::new()
            .name(format!("task-{id}"))
            .spawn(move || mgr.supervise(id, child, group_pid, file))
        {
            Ok(handle) => self.lock().handles.push(handle),
            Err(err) => {
                self.finish(id, How::NotStarted);
                return Err(format!("could not spawn task watcher: {err}"));
            }
        }
        Ok(id)
    }

    fn supervise(
        &self,
        id: u64,
        mut child: Child,
        group_pid: writfold_runtime::process::Pid,
        file: Option<PathBuf>,
    ) {
        let out = child.stdout.take();
        let err = child.stderr.take();
        let t_out = out.map(|pipe| {
            let mgr = self.clone();
            thread::spawn(move || mgr.pump(id, pipe))
        });
        let t_err = err.map(|pipe| {
            let mgr = self.clone();
            thread::spawn(move || mgr.pump(id, pipe))
        });
        let limit = self
            .lock()
            .tasks
            .get(&id)
            .map_or(Duration::from_secs(8 * 3600), |t| t.limit);
        let started = Instant::now();
        let how = loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let code = status.code().unwrap_or(1);
                    break How::Exit { code, whole: true };
                }
                Ok(None) => {
                    if started.elapsed() >= limit {
                        let escaped = group::family(group_pid, &[]);
                        group::end_group(group_pid, GRACE);
                        group::kill_family_with(group_pid, &escaped);
                        drop(child.wait());
                        break How::Limit;
                    }
                    thread::sleep(Duration::from_millis(25));
                }
                Err(_) => {
                    break How::Exit {
                        code: 1,
                        whole: false,
                    };
                }
            }
        };
        if let Some(h) = t_out {
            drop(h.join());
        }
        if let Some(h) = t_err {
            drop(h.join());
        }
        let _ = file;
        self.finish(id, how);
    }

    fn pump(&self, id: u64, mut pipe: impl Read) {
        let mut buf = [0_u8; 4096];
        loop {
            let n = match pipe.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            let chunk = &buf[..n];
            let update = {
                let mut g = self.lock();
                if let Some(t) = g.tasks.get_mut(&id) {
                    if t.bytes.len().saturating_add(chunk.len()) <= MOST_BYTES {
                        t.bytes.extend_from_slice(chunk);
                    } else {
                        let room = MOST_BYTES.saturating_sub(t.bytes.len());
                        t.bytes.extend_from_slice(&chunk[..room]);
                        t.truncated = true;
                    }
                    let text = String::from_utf8_lossy(chunk);
                    for line in text.lines() {
                        t.lines = t.lines.saturating_add(1);
                        let trimmed = line.trim();
                        if !trimmed.is_empty() {
                            t.last_line = trimmed.chars().take(200).collect();
                        }
                    }
                    Some((t.lines, t.last_line.clone()))
                } else {
                    None
                }
            };
            self.inner.1.notify_all();
            if let Some((lines, last_line)) = update {
                self.emit(TaskEvent::Output {
                    id,
                    lines,
                    last_line,
                });
            }
        }
    }

    fn finish(&self, id: u64, how: How) {
        let changed = {
            let mut g = self.lock();
            if let Some(t) = g.tasks.get_mut(&id) {
                if matches!(t.task.state, State::Running) {
                    t.task.state = State::Ended(how);
                    t.group_pid = None;
                    t._watcher = None;
                    true
                } else {
                    false
                }
            } else {
                false
            }
        };
        self.inner.1.notify_all();
        if changed {
            self.emit(TaskEvent::End {
                id,
                how,
                ended_ms: now_ms(),
            });
        }
    }

    /// Stop a running task and its entire process group (TERM -> KILL).
    pub fn stop(&self, id: u64, by: Stopper) -> Result<String, String> {
        let target = {
            let mut g = self.lock();
            let Some(t) = g.tasks.get_mut(&id) else {
                return Err(format!("no background task {id}"));
            };
            if !matches!(t.task.state, State::Running) {
                return Ok(format!("task {id} had already ended"));
            }
            let pid = t.group_pid.take();
            let escaped = pid.map_or_else(Vec::new, |p| group::family(p, &[]));
            t.task.state = State::Ended(How::Stopped(by));
            t._watcher = None;
            (pid, escaped, t.command.clone(), t.why.clone())
        };
        self.inner.1.notify_all();
        if let Some(pid) = target.0 {
            group::end_group(pid, GRACE);
            group::kill_family_with(pid, &target.1);
        }
        self.emit(TaskEvent::End {
            id,
            how: How::Stopped(by),
            ended_ms: now_ms(),
        });
        let why = if target.3.is_empty() {
            String::new()
        } else {
            format!(" ({})", target.3)
        };
        Ok(format!("stopped task {id}: `{}`{why}", target.2))
    }

    /// Stop every running task (called on session end / `Drop`).
    pub fn stop_all(&self) {
        let ids: Vec<u64> = {
            let g = self.lock();
            g.tasks
                .iter()
                .filter(|(_, t)| matches!(t.task.state, State::Running))
                .map(|(id, _)| *id)
                .collect()
        };
        for id in ids {
            drop(self.stop(id, Stopper::Operator));
        }
    }

    /// Read new output since the last read, advancing the read cursor.
    pub fn read_new(&self, id: u64) -> Result<(String, State, bool), String> {
        let mut g = self.lock();
        let Some(t) = g.tasks.get_mut(&id) else {
            return Err(format!("no background task {id}"));
        };
        let start = t.read_cursor.min(t.bytes.len());
        let end = t.bytes.len().min(start.saturating_add(READ_LIMIT));
        let slice = &t.bytes[start..end];
        t.read_cursor = end;
        let more = end < t.bytes.len() || t.truncated;
        Ok((
            String::from_utf8_lossy(slice).into_owned(),
            t.task.state,
            more,
        ))
    }

    /// Wait until `id` ends (when `until_end == true`) or writes new output
    /// (when `until_end == false`), up to `timeout`.
    pub fn wait(
        &self,
        id: u64,
        until_end: bool,
        timeout: Duration,
    ) -> Result<(String, State, bool), String> {
        let deadline = Instant::now() + timeout;
        let mut g = self.lock();
        loop {
            let Some(t) = g.tasks.get(&id) else {
                return Err(format!("no background task {id}"));
            };
            let ended = !matches!(t.task.state, State::Running);
            let has_new = t.bytes.len() > t.read_cursor;
            if ended || (!until_end && has_new) {
                break;
            }
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                break;
            };
            let (guard, _) = self
                .inner
                .1
                .wait_timeout(g, left.min(Duration::from_millis(200)))
                .unwrap_or_else(PoisonError::into_inner);
            g = guard;
        }
        drop(g);
        self.read_new(id)
    }

    /// Whether any running marked task owned by `MAIN` exists right now
    /// (consulted by `CorePolicy::goal_owed` so a turn ending while waiting
    /// on a marked background task is not refused by an open goal, #1604).
    pub fn has_running_marked_main(&self) -> bool {
        let g = self.lock();
        g.tasks.values().any(|t| {
            t.task.owner == writfold_core::native::task::MAIN
                && t.task.marked
                && matches!(t.task.state, State::Running)
        })
    }

    /// Full retained output lines of task `id`, for the interactive pager (#950).
    pub fn full_output(&self, id: u64) -> Vec<String> {
        let Some(snap) = self.snapshot(id) else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&snap.bytes);
        if text.is_empty() {
            return vec!["(no output yet)".to_owned()];
        }
        text.lines().map(str::to_owned).collect()
    }

    /// Snapshot of task state + retained bytes for `read task:N`.
    pub fn snapshot(&self, id: u64) -> Option<Snapshot> {
        let g = self.lock();
        let t = g.tasks.get(&id)?;
        let bytes = if let Some(path) = &t.file
            && t.bytes.is_empty()
            && let Ok(disk) = std::fs::read(path)
        {
            disk
        } else {
            t.bytes.clone()
        };
        Some(Snapshot {
            task: t.task,
            bytes,
        })
    }
}

impl Drop for TaskManager {
    fn drop(&mut self) {
        if Arc::strong_count(&self.inner) == 1 {
            self.stop_all();
            let handles = std::mem::take(&mut self.lock().handles);
            for handle in handles {
                drop(handle.join());
            }
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

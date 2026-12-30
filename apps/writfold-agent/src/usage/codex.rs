//! Asking the operator's own Codex CLI what is left on a ChatGPT plan
//! (#1114): one `codex app-server` for one question, on a thread of its own,
//! in an empty folder, told nothing of the session, and stopped with all it
//! started when it has answered, when the time is up or when the session
//! ends. No thread is started in it, so no model is called.
use super::left;
use rustix::process::Pid;
use serde_json::{Value, json};
use std::{
    ffi::{OsStr, OsString},
    fs::{self, DirBuilder},
    io::{self, BufRead, BufReader, Read, Write},
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    time::{Duration, Instant},
};
use writfold_harness_view::usage::asked::{Answer, Asked};
use writfold_runtime::process::{self, Watcher};

/// The time for the whole exchange.
pub const LIMIT: Duration = Duration::from_secs(5);
/// The least seconds between two questions for the status line.
const AGAIN: u64 = 300;
/// The longest line of an answer that is read.
const LINE: u64 = 1 << 20;
/// The most of an error's words that is kept.
const WHY: usize = 80;

/// An answer, and when it arrived, in seconds since 1970.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Kept {
    pub at: u64,
    pub answer: Answer,
}

/// Where to ask from.
#[derive(Clone, Debug)]
pub struct Ground {
    /// The operator's environment as this process has it.
    pub env: Vec<(OsString, OsString)>,
    /// The session's work tree and knowledge base: nothing in them is run,
    /// and neither is named to Codex.
    pub trees: Vec<PathBuf>,
    /// The empty folder Codex is started in.
    pub folder: PathBuf,
    pub limit: Duration,
}

#[derive(Debug, Default)]
struct State {
    /// The session ended.
    closed: bool,
    asking: bool,
    /// When the last question was put.
    asked: Option<u64>,
    /// How many answers have arrived.
    answers: u64,
    /// The group of the process that runs now.
    running: Option<Pid>,
    kept: Option<Kept>,
    /// The newest answer that stated numbers, and when.
    stated: Option<(u64, Box<Asked>)>,
}

/// The session's way of asking. Off by default.
#[derive(Debug, Default)]
pub struct Codex {
    ground: Option<Arc<Ground>>,
    state: Arc<Mutex<State>>,
    /// Told once an answer is kept.
    pub wake: crate::wake::Bell,
}

fn held(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn kill(group: Pid) {
    process::kill_family(group);
}

impl Codex {
    pub fn at(ground: Ground) -> Self {
        Codex {
            ground: Some(Arc::new(ground)),
            state: Arc::default(),
            wake: Default::default(),
        }
    }

    /// The operator's, unless their harness file or a project's says
    /// `[usage] ask = false`.
    pub fn open(project: &[PathBuf], trees: Vec<PathBuf>) -> Self {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let enabled = crate::standings::asks(home.as_deref(), project);
        Self::open_enabled(enabled, trees)
    }

    pub fn open_enabled(enabled: bool, trees: Vec<PathBuf>) -> Self {
        if !enabled {
            return Codex::default();
        }
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let state = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from);
        match super::place(state, home.as_deref()) {
            Some(record) => Codex::at(Ground {
                env: std::env::vars_os().collect(),
                trees,
                folder: record.with_file_name("codex"),
                limit: LIMIT,
            }),
            None => Codex::default(),
        }
    }

    /// Ask now, unless a question is already on its way. It returns at once.
    pub fn ask(&self) {
        let Some(ground) = &self.ground else {
            return;
        };
        {
            let mut state = held(&self.state);
            if state.closed || state.asking {
                return;
            }
            state.asking = true;
            state.asked = Some(crate::auth::now());
        }
        let (ground, state) = (ground.clone(), self.state.clone());
        let wake = self.wake.clone();
        writfold_runtime::threads::spawn(move || {
            let answer = ask(&ground, &state);
            super::day::learn_zone();
            let mut state = held(&state);
            state.asking = false;
            state.answers = state.answers.saturating_add(1);
            let at = crate::auth::now();
            if let Answer::Stated(said) = &answer {
                state.stated = Some((at, said.clone()));
            }
            state.kept = Some(Kept { at, answer });
            drop(state);
            wake.wake();
        });
    }

    /// Ask for the status line: at most once in [`AGAIN`] seconds.
    pub fn ask_again(&self) {
        let asked = held(&self.state).asked;
        if asked.is_none_or(|at| crate::auth::now().saturating_sub(at) >= AGAIN) {
            self.ask();
        }
    }

    /// Whether Codex is asked at all.
    pub fn on(&self) -> bool {
        self.ground.is_some()
    }

    /// How many answers have arrived.
    pub fn answers(&self) -> u64 {
        held(&self.state).answers
    }

    /// Whether a question is on its way.
    pub fn asking(&self) -> bool {
        held(&self.state).asking
    }

    /// The newest numbers of this session: a later failure leaves them.
    pub fn stated(&self) -> Option<(u64, Box<Asked>)> {
        held(&self.state).stated.clone()
    }

    /// The newest answer of this session.
    pub fn kept(&self) -> Option<Kept> {
        held(&self.state).kept.clone()
    }
}

impl Drop for Codex {
    fn drop(&mut self) {
        let mut state = held(&self.state);
        state.closed = true;
        if let Some(group) = state.running.take() {
            kill(group);
        }
    }
}

/// Whether `path` is under one of the session's trees, however it is spelt.
fn inside(path: &Path, trees: &[PathBuf]) -> bool {
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    let path = real(path);
    trees.iter().any(|tree| path.starts_with(real(tree)))
}

/// The operator's `PATH` without what a project could put a program in: a
/// relative entry, or one under the session's trees.
fn search(ground: &Ground) -> Vec<PathBuf> {
    let path = (ground.env.iter()).find(|(name, _)| name == "PATH");
    path.map(|(_, path)| std::env::split_paths(path).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|dir| dir.is_absolute() && !inside(dir, &ground.trees))
        .collect()
}

fn runs(path: &Path) -> bool {
    let file = fs::metadata(path);
    file.is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
}

/// The operator's `codex`, or what to say when there is none to run.
fn find(ground: &Ground) -> Result<PathBuf, Answer> {
    let outside = (search(ground).into_iter())
        .map(|dir| dir.join("codex"))
        .find(|path| runs(path) && !inside(path, &ground.trees));
    outside.ok_or_else(|| {
        let path = (ground.env.iter()).find(|(name, _)| name == "PATH");
        let planted = path.is_some_and(|(_, path)| {
            std::env::split_paths(path)
                .filter(|dir| dir.is_absolute())
                .map(|dir| dir.join("codex"))
                .any(|path| runs(&path) && inside(&path, &ground.trees))
        });
        match planted {
            true => Answer::Inside,
            false => Answer::NotInstalled,
        }
    })
}

/// Whether Codex gets this variable: none of the session's, and no key.
fn passed(name: &OsStr) -> bool {
    let name = name.to_string_lossy();
    !(name.starts_with("WRITFOLD_")
        || matches!(&*name, "OPENAI_API_KEY" | "PWD" | "OLDPWD" | "PATH"))
}

fn start(ground: &Ground, program: &Path) -> io::Result<(Child, Pid, Watcher)> {
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&ground.folder)?;
    let path = std::env::join_paths(search(ground)).map_err(io::Error::other)?;
    let mut command = Command::new(program);
    command
        .arg("app-server")
        .current_dir(&ground.folder)
        .env_clear()
        .envs(ground.env.iter().filter(|(name, _)| passed(name)).cloned())
        .env("PATH", path)
        .env("PWD", &ground.folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    process::spawn_group(&mut command)
}

fn silent(why: impl Into<String>) -> Answer {
    Answer::Silent {
        version: None,
        why: why.into(),
    }
}

/// One process for one question, gone when this returns.
fn ask(ground: &Ground, state: &Mutex<State>) -> Answer {
    let program = match find(ground) {
        Ok(program) => program,
        Err(answer) => return answer,
    };
    let until = Instant::now() + ground.limit;
    // The lock is held over the start, so that the session's end cannot fall
    // between the start and the note of what to stop.
    let (mut child, watcher) = {
        let mut held = held(state);
        if held.closed {
            return silent("the session ended");
        }
        match start(ground, &program) {
            Ok((child, group, watcher)) => {
                held.running = Some(group);
                (child, watcher)
            }
            Err(why) => return silent(format!("it did not start: {why}")),
        }
    };
    let answer = match (child.stdin.take(), child.stdout.take()) {
        (Some(input), Some(output)) => Talk::new(input, output, (until, ground.limit)).exchange(),
        _ => silent("it gave no pipes"),
    };
    // Before the process is reaped, while its number is still its own.
    if let Some(group) = held(state).running.take() {
        process::end_group(group, process::GRACE);
    }
    drop(watcher);
    // It is ended: waiting only reaps it.
    drop(child.wait());
    answer
}

/// Why a request has no result.
enum Refused {
    /// An error's code and words.
    Error(i64, String),
    Gone(String),
}

struct Talk {
    input: ChildStdin,
    lines: Receiver<String>,
    until: Instant,
    limit: Duration,
    version: Option<String>,
}

/// The lines of `output`, read off this thread so that a wait can end.
fn lines(output: ChildStdout) -> Receiver<String> {
    let (send, receive) = mpsc::channel();
    writfold_runtime::threads::spawn(move || {
        let mut output = BufReader::new(output);
        loop {
            let mut line = Vec::new();
            let read = (&mut output).take(LINE).read_until(b'\n', &mut line);
            let whole = line.ends_with(b"\n");
            if !matches!(read, Ok(more) if more > 0 && whole) {
                return;
            }
            if send
                .send(String::from_utf8_lossy(&line).into_owned())
                .is_err()
            {
                return;
            }
        }
    });
    receive
}

impl Talk {
    fn new(input: ChildStdin, output: ChildStdout, (until, limit): (Instant, Duration)) -> Self {
        Talk {
            input,
            lines: lines(output),
            until,
            limit,
            version: None,
        }
    }

    fn say(&mut self, message: &Value) -> Result<(), Refused> {
        writeln!(self.input, "{message}")
            .map_err(|why| Refused::Gone(format!("it stopped reading: {why}")))
    }

    fn late(&self) -> Refused {
        Refused::Gone(format!("no answer in {} s", self.limit.as_secs_f32()))
    }

    /// The result of one request. Anything else it says is passed over.
    fn request(&mut self, id: u64, mut message: Value) -> Result<Value, Refused> {
        message["id"] = json!(id);
        self.say(&message)?;
        loop {
            let left = self.until.saturating_duration_since(Instant::now());
            let line = match self.lines.recv_timeout(left) {
                Ok(line) => line,
                Err(RecvTimeoutError::Timeout) => return Err(self.late()),
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(Refused::Gone("it ended without answering".to_owned()));
                }
            };
            let Ok(mut said) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if said["id"] != json!(id) || said.get("method").is_some() {
                continue;
            }
            if let Some(error) = said.get("error") {
                let code = error["code"].as_i64().unwrap_or(0);
                let words = error["message"].as_str().unwrap_or("an error");
                return Err(Refused::Error(code, words.chars().take(WHY).collect()));
            }
            return Ok(said["result"].take());
        }
    }

    fn answers(&mut self) -> Result<Answer, (&'static str, Refused)> {
        let client = json!({"name": "writfold", "version": crate::VERSION});
        let hello = json!({"method": "initialize", "params": {"clientInfo": client}});
        let hello = self.request(1, hello).map_err(|why| ("initialize", why))?;
        // `writfold/0.174.0 (...)`: the number is Codex's own.
        self.version = (hello["userAgent"].as_str())
            .and_then(|agent| agent.split_once('/'))
            .and_then(|(_, rest)| rest.split_whitespace().next())
            .map(|version| version.chars().take(WHY).collect());
        self.say(&json!({"method": "initialized"}))
            .map_err(|why| ("initialize", why))?;
        let account = json!({"method": "account/read", "params": {"refreshToken": false}});
        let account = self
            .request(2, account)
            .map_err(|why| ("account/read", why))?;
        if account["account"].is_null() && account["requiresOpenaiAuth"] == true {
            return Ok(Answer::SignedOut);
        }
        let limits = json!({"method": "account/rateLimits/read"});
        let limits = self
            .request(3, limits)
            .map_err(|why| ("account/rateLimits/read", why))?;
        Ok(Answer::Stated(Box::new(left::read(&account, &limits))))
    }

    fn exchange(mut self) -> Answer {
        let answer = self.answers();
        answer.unwrap_or_else(|(method, refused)| Answer::Silent {
            version: self.version.take(),
            why: match refused {
                // JSON-RPC's "method not found".
                Refused::Error(-32_601, _) => format!("this version has no {method}"),
                Refused::Error(_, words) => format!("{method}: {words}"),
                Refused::Gone(why) => why,
            },
        })
    }
}

#[cfg(test)]
mod tests;

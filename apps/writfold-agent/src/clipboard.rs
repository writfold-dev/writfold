//! The system clipboard, for what is selected on the full screen (#873,
//! #953). The text goes to the first program of this machine that takes it;
//! where there is no program, to the terminal itself (OSC 52), which is also
//! the way over SSH. It is given on standard input, never an argument, which
//! other users could read, and it is not logged or journaled.
use std::{
    io,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
#[cfg(not(loom))]
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
#[cfg(not(loom))]
use tokio::process::Command;

/// The most bytes a terminal is asked to take through OSC 52.
const OSC_LIMIT: usize = 74_994;

/// How long a program has to take the text.
const PATIENCE: Duration = Duration::from_secs(5);

/// How long its first line of error is waited for once it has ended.
const LAST_WORD: Duration = Duration::from_millis(200);

/// Reads UTF-8 whatever the console's code page is.
const POWERSHELL: &str = "$in = [Console]::OpenStandardInput(); \
    $r = New-Object IO.StreamReader($in, [Text.Encoding]::UTF8); \
    Set-Clipboard -Value $r.ReadToEnd()";

/// The bytes a program reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reads {
    Utf8,
    /// UTF-16LE behind a byte order mark: without it `clip.exe` reads in the
    /// console's code page.
    Utf16,
}

impl Reads {
    fn bytes(self, text: &str) -> Vec<u8> {
        match self {
            Reads::Utf8 => text.as_bytes().to_vec(),
            Reads::Utf16 => std::iter::once(0xfeff)
                .chain(text.encode_utf16())
                .flat_map(u16::to_le_bytes)
                .collect(),
        }
    }
}

/// A program that takes the text on its standard input.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Program {
    /// What it is called on screen.
    pub name: &'static str,
    /// What is run: the name, or the whole path where `PATH` has it not.
    pub run: PathBuf,
    pub args: Vec<String>,
    pub reads: Reads,
}

impl Program {
    fn new(name: &'static str, args: &[&str]) -> Self {
        Program {
            name,
            run: name.into(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            reads: Reads::Utf8,
        }
    }
}

/// One way to the clipboard.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Way {
    /// A clipboard program of this machine.
    Program(Program),
    /// tmux's buffer, which it passes on to the terminal it runs in.
    Tmux(Program),
    Terminal,
}

/// How a copy went.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Went {
    /// This program took the text and exited 0.
    Taken(&'static str),
    /// Only the terminal was asked. The bytes it must be written, if tmux
    /// did not already pass them on.
    Sent(Option<String>),
    /// Why the text is nowhere.
    Failed(String),
}

/// The ways to try, best first, from what the environment says. `clip` is
/// what to run for `clip.exe` (see [`clip`]).
pub fn ways(var: impl Fn(&str) -> bool, mac: bool, clip: &Path) -> Vec<Way> {
    let mut out = Vec::new();
    let mut add = |program: Program| out.push(Way::Program(program));
    // A program here would fill the clipboard of the far machine.
    let far = var("SSH_CONNECTION") || var("SSH_TTY");
    if !far {
        if mac {
            add(Program::new("pbcopy", &[]));
        }
        if var("WSL_DISTRO_NAME") {
            add(Program {
                run: clip.to_owned(),
                reads: Reads::Utf16,
                ..Program::new("clip.exe", &[])
            });
            let args = ["-NoProfile", "-NonInteractive", "-Command", POWERSHELL];
            add(Program::new("powershell.exe", &args));
        }
        if var("WAYLAND_DISPLAY") {
            add(Program::new("wl-copy", &[]));
        }
        if var("DISPLAY") {
            add(Program::new("xclip", &["-selection", "clipboard"]));
            add(Program::new("xsel", &["--clipboard", "--input"]));
        }
    }
    if var("TMUX") {
        // `-w` passes it on to the terminal tmux runs in.
        out.push(Way::Tmux(Program::new("tmux", &["load-buffer", "-w", "-"])));
    }
    out.push(Way::Terminal);
    out
}

/// What to run for `clip.exe`: its name where a folder of `path` has it,
/// else its full path under the Windows system folder of the drive that is
/// mounted under `root`. A sandboxed or trimmed `PATH` leaves the Windows
/// folders out.
pub fn clip(path: Option<&std::ffi::OsStr>, root: &Path) -> PathBuf {
    let name = PathBuf::from("clip.exe");
    let listed = path
        .is_some_and(|path| std::env::split_paths(path).any(|folder| folder.join(&name).is_file()));
    if listed {
        return name;
    }
    // `[automount] root` of /etc/wsl.conf moves the drives from /mnt.
    let conf = std::fs::read_to_string(root.join("etc/wsl.conf")).unwrap_or_default();
    let mounts = automount(&conf).unwrap_or("/mnt/");
    let under = root
        .join(mounts.trim_start_matches('/'))
        .join("c/Windows/System32/clip.exe");
    if under.is_file() { under } else { name }
}

/// The `root` key of the `[automount]` section.
fn automount(conf: &str) -> Option<&str> {
    let mut inside = false;
    for line in conf.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[automount]";
        } else if let Some((key, value)) = line.split_once('=')
            && inside
            && key.trim() == "root"
        {
            return Some(value.trim().trim_matches('"'));
        }
    }
    None
}

/// Why a program did not take the text.
enum Refused {
    /// It is not on this machine: the next way is tried.
    Absent,
    /// It is, and it failed, in these words.
    Said(String),
}

/// Give `text` to `program` asynchronously via Tokio's process & pipe I/O (#1895).
fn give(program: &Program, text: &str, patience: Duration) -> Result<(), Refused> {
    let name = program.name;
    let said = |words: String| Refused::Said(format!("{name}: {words}"));
    crate::runtime::block_on(give_async(program, text, patience))
        .unwrap_or_else(|| Err(said("async runtime unavailable".to_owned())))
}

#[cfg(all(test, loom))]
async fn give_async(_program: &Program, _text: &str, _patience: Duration) -> Result<(), Refused> {
    Err(Refused::Absent)
}

#[cfg(not(loom))]
async fn give_async(program: &Program, text: &str, patience: Duration) -> Result<(), Refused> {
    let name = program.name;
    let said = |words: String| Refused::Said(format!("{name}: {words}"));
    let mut child = match Command::new(&program.run)
        .args(&program.args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
    {
        Ok(child) => child,
        Err(why) if why.kind() == io::ErrorKind::NotFound => return Err(Refused::Absent),
        Err(why) => return Err(said(why.to_string())),
    };
    let (err_tx, err_rx) = tokio::sync::oneshot::channel();
    let scope = crate::runtime::Scope::new();
    if let Some(errors) = child.stderr.take() {
        scope.spawn(async move {
            let mut line = Vec::new();
            if BufReader::new(errors)
                .read_until(b'\n', &mut line)
                .await
                .is_ok()
            {
                let _ = err_tx.send(String::from_utf8_lossy(&line).trim().to_owned());
            }
        });
    }
    let bytes = program.reads.bytes(text);
    let (wrote_tx, wrote_rx) = tokio::sync::oneshot::channel();
    if let Some(mut to) = child.stdin.take() {
        scope.spawn(async move {
            let ok = to.write_all(&bytes).await.is_ok() && to.shutdown().await.is_ok();
            let _ = wrote_tx.send(ok);
        });
    }
    let status = match tokio::time::timeout(patience, child.wait()).await {
        Ok(Ok(status)) => status,
        Ok(Err(why)) => return Err(said(why.to_string())),
        Err(_) => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            let waited = patience.as_secs();
            return Err(said(format!("did not end in {waited} s")));
        }
    };
    if !status.success() {
        let line = tokio::time::timeout(LAST_WORD, err_rx)
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();
        return Err(match line.strip_prefix(name) {
            Some(rest) => said(rest.trim_start_matches(':').trim().to_owned()),
            None if line.is_empty() => said(status.to_string()),
            None => said(line),
        });
    }
    let taken = tokio::time::timeout(LAST_WORD, wrote_rx)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or(false);
    taken
        .then_some(())
        .ok_or_else(|| said("did not read the text".to_owned()))
}

/// Copy `text` the first way that works. It waits for the program, so it runs
/// on a thread of its own. The terminal is asked only when no clipboard
/// program is on the machine: one that is and fails is said.
pub fn copy(ways: &[Way], text: &str) -> Went {
    copy_within(ways, text, PATIENCE)
}

fn copy_within(ways: &[Way], text: &str, patience: Duration) -> Went {
    let mut failed = None;
    for way in ways {
        match way {
            Way::Program(program) => match give(program, text, patience) {
                Ok(()) => return Went::Taken(program.name),
                Err(Refused::Absent) => {}
                Err(Refused::Said(why)) => {
                    failed.get_or_insert(why);
                }
            },
            Way::Tmux(program) => {
                if give(program, text, patience).is_ok() {
                    return Went::Sent(None);
                }
            }
            Way::Terminal => break,
        }
    }
    if let Some(why) = failed {
        return Went::Failed(why);
    }
    if !ways.contains(&Way::Terminal) {
        return Went::Failed("no clipboard program was found".to_owned());
    }
    match osc(text) {
        Some(bytes) => Went::Sent(Some(bytes)),
        None => Went::Failed(format!(
            "no clipboard program was found, and {} KB is too much to send to the terminal",
            text.len().div_ceil(1000)
        )),
    }
}

/// The sequence that asks the terminal to hold `text`, if it is short enough.
fn osc(text: &str) -> Option<String> {
    // The standard alphabet, padded.
    let mut coded = crate::auth::b64::encode(text.as_bytes())
        .replace('-', "+")
        .replace('_', "/");
    while !coded.len().is_multiple_of(4) {
        coded.push('=');
    }
    (coded.len() <= OSC_LIMIT).then(|| format!("\x1b]52;c;{coded}\x07"))
}

#[cfg(test)]
mod tests;

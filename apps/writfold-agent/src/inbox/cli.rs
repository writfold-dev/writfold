//! CLI verbs for sitting mail (#1082): `send`, `wait`, `stop`.
use super::format::{self, MAX_TEXT_BYTES, Record};
use super::wait::{self, WaitArgs};
use crate::{absent, digest, journal, last_word, sessions::Folder, start};
use clap::Parser;
use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use writfold_core::native::absent as core_absent;
use writfold_harness::{bus::Sender, event::Event};

const WAIT_TAKEN: Duration = Duration::from_secs(5);
const POLL: Duration = Duration::from_millis(20);
static NEXT_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Parser)]
#[command(
    name = "writfold-agent send",
    about = "Send a message to a running driven sitting"
)]
struct SendOpts {
    /// Session ID of the running driven sitting.
    id: String,
    /// Recipient agent address (only `main` in this release; see #919).
    #[arg(long, default_value = "main")]
    to: String,
    /// Caller-chosen message ID (default: generated `m-<hex>`).
    #[arg(long = "id", value_name = "M")]
    msg_id: Option<String>,
    /// Project knowledge base directory.
    #[arg(long, value_name = "DIR")]
    kb: Option<PathBuf>,
    /// Message text, or `-` to read from standard input.
    text: String,
}

#[derive(Parser)]
#[command(
    name = "writfold-agent wait",
    about = "Follow a driven sitting's journal and wait for status or end"
)]
struct WaitOpts {
    /// Session ID to follow.
    id: String,
    /// Wait at most N seconds (0 returns status immediately).
    #[arg(long, value_name = "N")]
    seconds: Option<u64>,
    /// Print only transcript rows after ROW.
    #[arg(long, default_value_t = 0, value_name = "ROW")]
    after: usize,
    /// Project knowledge base directory.
    #[arg(long, value_name = "DIR")]
    kb: Option<PathBuf>,
}

#[derive(Parser)]
#[command(
    name = "writfold-agent stop",
    about = "Signal a running driven sitting to stop"
)]
struct StopOpts {
    /// Session ID of the running driven sitting.
    id: String,
    /// Project knowledge base directory.
    #[arg(long, value_name = "DIR")]
    kb: Option<PathBuf>,
}

/// Driven-sitting bounds extracted from CLI arguments (`--requests`, `--seconds`).
#[derive(Clone, Copy, Debug, Default)]
pub struct DrivenBounds {
    pub requests: Option<u64>,
    pub seconds: Option<u64>,
}

/// Strip `--requests N` and `--seconds N` from top-level invocation args before
/// `Options::parse_from` so `Options` keeps its fixed field budget (#1082).
pub fn extract_bounds(raw: &[String]) -> Result<(Vec<String>, DrivenBounds), String> {
    let mut kept = Vec::with_capacity(raw.len());
    let mut bounds = DrivenBounds::default();
    let mut i = 0;
    while i < raw.len() {
        let arg = &raw[i];
        if arg == "--" {
            kept.extend_from_slice(&raw[i..]);
            break;
        }
        if let Some(val) = arg.strip_prefix("--requests=") {
            bounds.requests = Some(parse_u64("--requests", val)?);
        } else if arg == "--requests" {
            i += 1;
            let val = raw.get(i).ok_or("--requests requires a number")?;
            bounds.requests = Some(parse_u64("--requests", val)?);
        } else if let Some(val) = arg.strip_prefix("--seconds=") {
            bounds.seconds = Some(parse_u64("--seconds", val)?);
        } else if arg == "--seconds" {
            i += 1;
            let val = raw.get(i).ok_or("--seconds requires a number")?;
            bounds.seconds = Some(parse_u64("--seconds", val)?);
        } else {
            kept.push(arg.clone());
        }
        i += 1;
    }
    Ok((kept, bounds))
}

fn parse_u64(flag: &str, value: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("{flag} expects a non-negative integer, got {value:?}"))
}

/// Dispatch `send`, `wait`, or `stop`, or return `None` for other commands.
pub fn main_with(args: &[String]) -> Option<ExitCode> {
    let (first, _) = args.split_first()?;
    match first.as_str() {
        "send" => Some(dispatch_send(args)),
        "wait" => Some(dispatch_wait(args)),
        "stop" => Some(dispatch_stop(args)),
        _ => None,
    }
}

fn dispatch_send(args: &[String]) -> ExitCode {
    let opts = match SendOpts::try_parse_from(args) {
        Ok(opts) => opts,
        Err(why) => return clap_exit(why),
    };
    match run_send(&opts, &mut io::stdin().lock(), &mut io::stdout().lock()) {
        Ok(code) => ExitCode::from(code),
        Err((code, why)) => {
            last_word::say(format_args!("writfold: {why}"));
            ExitCode::from(code)
        }
    }
}

fn dispatch_wait(args: &[String]) -> ExitCode {
    let opts = match WaitOpts::try_parse_from(args) {
        Ok(opts) => opts,
        Err(why) => return clap_exit(why),
    };
    let journal_path = match resolve_session(&opts.id, opts.kb.clone()) {
        Ok(path) => path,
        Err(why) => {
            last_word::say(format_args!("writfold: {why}"));
            return ExitCode::from(2);
        }
    };
    let args = WaitArgs {
        session: &opts.id,
        journal_path: &journal_path,
        seconds: opts.seconds,
        after: opts.after,
    };
    match wait::run(args, &mut io::stdout().lock()) {
        Ok(code) => ExitCode::from(code),
        Err(why) => {
            last_word::say(format_args!("writfold: {why}"));
            ExitCode::from(2)
        }
    }
}

fn dispatch_stop(args: &[String]) -> ExitCode {
    let opts = match StopOpts::try_parse_from(args) {
        Ok(opts) => opts,
        Err(why) => return clap_exit(why),
    };
    match run_stop(&opts, &mut io::stdout().lock()) {
        Ok(code) => ExitCode::from(code),
        Err((code, why)) => {
            last_word::say(format_args!("writfold: {why}"));
            ExitCode::from(code)
        }
    }
}

fn clap_exit(why: clap::Error) -> ExitCode {
    let code = u8::try_from(why.exit_code()).unwrap_or(2);
    let told = why.print();
    ExitCode::from(if told.is_err() { 1 } else { code })
}

fn resolve_session(id: &str, kb: Option<PathBuf>) -> Result<PathBuf, String> {
    let cwd = std::env::current_dir().map_err(|why| why.to_string())?;
    let home = std::env::home_dir().ok_or("no home folder")?;
    let kb = start::kb(kb, &cwd, &home)?;
    if !kb.root.exists() {
        return Err("no knowledge base found for this work tree; next: pass --kb DIR".to_owned());
    }
    let folder = Folder::of(&kb.root, &cwd)?;
    folder.check_read(id).map_err(|why| {
        format!("{why}; next: start a driven sitting with --session {id} --prompt")
    })?;
    Ok(folder.path(id))
}

fn ensure_driven_live(id: &str, journal_path: &Path) -> Result<PathBuf, (u8, String)> {
    let read = match journal::view(journal_path) {
        Ok(Some(read)) => read,
        Ok(None) => {
            return Err((
                2,
                format!("no session {id} in this work tree; next: start one with --prompt"),
            ));
        }
        Err(why) => return Err((2, format!("session {id}: {why}; next: check the journal"))),
    };
    if core_absent::had_operator(absent::sat(&read.rows)) {
        return Err((
            2,
            format!(
                "session {id} ran at a terminal; a program may mail only a driven sitting; next: start a driven sitting with --prompt"
            ),
        ));
    }
    if !journal::is_locked(journal_path) {
        return Err((
            2,
            format!(
                "session {id} has no sitting running; next: continue it with --resume {id} --prompt"
            ),
        ));
    }
    Ok(format::beside_journal(journal_path))
}

fn fresh_id(prefix: char) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed);
    let hash = digest::of_text(&format!("{prefix}-{}-{nanos}-{seq}", std::process::id()));
    let short: String = hash.trim_start_matches("sha256:").chars().take(8).collect();
    format!("{prefix}-{short}")
}

fn run_send(
    opts: &SendOpts,
    stdin: &mut impl io::Read,
    out: &mut impl io::Write,
) -> Result<u8, (u8, String)> {
    if opts.to != "main" {
        return Err((
            2,
            format!(
                "send --to {} is not supported yet (only main; mail to a child waits for #919); next: omit --to to mail main",
                opts.to
            ),
        ));
    }
    let text = if opts.text == "-" {
        let mut buf = Vec::new();
        stdin
            .take((MAX_TEXT_BYTES + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|why| (2, format!("could not read stdin: {why}")))?;
        if buf.len() > MAX_TEXT_BYTES {
            return Err((
                2,
                format!(
                    "message exceeds {MAX_TEXT_BYTES} bytes; next: put it in a file in the work tree and name the path"
                ),
            ));
        }
        String::from_utf8(buf).map_err(|_| {
            (
                2,
                "message on stdin is not valid UTF-8; next: pass UTF-8 text".to_owned(),
            )
        })?
    } else {
        opts.text.clone()
    };
    if text.len() > MAX_TEXT_BYTES {
        return Err((
            2,
            format!(
                "message is {} bytes (limit {MAX_TEXT_BYTES}); next: put it in a file in the work tree and name the path",
                text.len()
            ),
        ));
    }
    let msg_id = match &opts.msg_id {
        Some(id) if !id.trim().is_empty() && !id.contains('\n') => id.clone(),
        Some(_) => {
            return Err((
                2,
                "message --id must be non-empty single-line text; next: omit --id for a generated ID"
                    .to_owned(),
            ));
        }
        None => fresh_id('m'),
    };
    let record = Record::Mail {
        id: msg_id.clone(),
        to: opts.to.clone(),
        text,
    };
    // Validate encoded line length before touching the session or inbox.
    format::encode_line(&record).map_err(|why| (2, why))?;
    let journal_path = resolve_session(&opts.id, opts.kb.clone()).map_err(|why| (2, why))?;
    let inbox_path = ensure_driven_live(&opts.id, &journal_path)?;
    wait_for_opened(&opts.id, &journal_path, &inbox_path)?;
    if super::wait::already_recorded(&journal_path, &inbox_path, &msg_id) {
        writeln!(out, "{msg_id} already recorded").map_err(|why| (1, why.to_string()))?;
        return Ok(0);
    }
    format::append_record(&inbox_path, &record).map_err(|why| (2, why))?;
    let status = wait_for_mail_ack(&opts.id, &journal_path, &msg_id);
    writeln!(out, "{status}").map_err(|why| (1, why.to_string()))?;
    Ok(0)
}

/// Wait briefly for a freshly started sitting to append its `opened` marker.
fn wait_for_opened(id: &str, journal_path: &Path, inbox_path: &Path) -> Result<(), (u8, String)> {
    let deadline = Instant::now() + WAIT_TAKEN;
    loop {
        if inbox_is_open(inbox_path) {
            return Ok(());
        }
        if !journal::is_locked(journal_path) {
            return Err((
                2,
                format!(
                    "session {id} has no sitting running; next: continue it with --resume {id} --prompt"
                ),
            ));
        }
        if Instant::now() >= deadline {
            return Ok(());
        }
        std::thread::sleep(POLL);
    }
}

fn inbox_is_open(inbox_path: &Path) -> bool {
    let Ok(records) = format::scan_all(inbox_path) else {
        return false;
    };
    let mut open = false;
    for (_, raw) in records {
        match raw.parsed {
            Ok(Record::Opened { .. }) => open = true,
            Ok(Record::Closed { .. }) => open = false,
            _ => {}
        }
    }
    open
}

fn wait_for_mail_ack(session: &str, journal_path: &Path, msg_id: &str) -> String {
    let deadline = Instant::now() + WAIT_TAKEN;
    loop {
        if let Ok(Some(read)) = journal::view(journal_path) {
            if let Some(fate) = find_fate(&read, msg_id) {
                return match &fate.reason {
                    Some(why) => format!("{msg_id} {}: {why}", fate.outcome.word()),
                    None => format!("{msg_id} {}", fate.outcome.word()),
                };
            }
            if is_taken(&read, msg_id) {
                return format!("{msg_id} taken");
            }
        }
        if !journal::is_locked(journal_path) {
            // Re-check once more after observing unlock to avoid missing a final flush.
            if let Ok(Some(read)) = journal::view(journal_path)
                && let Some(fate) = find_fate(&read, msg_id)
            {
                return match &fate.reason {
                    Some(why) => format!("{msg_id} {}: {why}", fate.outcome.word()),
                    None => format!("{msg_id} {}", fate.outcome.word()),
                };
            }
            return format!("{msg_id} lapsed; next: --resume {session} --prompt");
        }
        if Instant::now() >= deadline {
            return format!("{msg_id} queued");
        }
        std::thread::sleep(POLL);
    }
}

fn find_fate<'a>(read: &'a journal::Read, msg_id: &str) -> Option<&'a journal::fate::Fate> {
    read.rows.iter().find_map(|row| match row {
        journal::Line::Fate(fate) if fate.id == msg_id => Some(fate),
        _ => None,
    })
}

fn is_taken(read: &journal::Read, msg_id: &str) -> bool {
    read.rows.iter().any(|row| {
        matches!(
            row,
            journal::Line::Applied(Event::OperatorMail {
                from: Sender::Program,
                id: Some(id),
                ..
            }) if id == msg_id
        )
    })
}

fn run_stop(opts: &StopOpts, out: &mut impl io::Write) -> Result<u8, (u8, String)> {
    let journal_path = resolve_session(&opts.id, opts.kb.clone()).map_err(|why| (2, why))?;
    let inbox_path = ensure_driven_live(&opts.id, &journal_path)?;
    let before_interrupts = count_interrupts(&journal_path);
    let stop_id = fresh_id('s');
    format::append_record(&inbox_path, &Record::Stop { id: stop_id }).map_err(|why| (2, why))?;
    let deadline = Instant::now() + WAIT_TAKEN;
    while Instant::now() < deadline {
        if !journal::is_locked(&journal_path) || count_interrupts(&journal_path) > before_interrupts
        {
            break;
        }
        std::thread::sleep(POLL);
    }
    writeln!(out, "stop taken").map_err(|why| (1, why.to_string()))?;
    Ok(0)
}

fn count_interrupts(journal_path: &Path) -> usize {
    let Ok(Some(read)) = journal::view(journal_path) else {
        return 0;
    };
    read.rows
        .iter()
        .filter(|row| matches!(row, journal::Line::Applied(Event::Interrupt { .. })))
        .count()
}

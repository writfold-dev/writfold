//! `writfold login | logout [--forget] | status [PROVIDER]`: the same sign-in as
//! the terminal's `/login`, from a shell. The key is read from the
//! terminal with echo off, or from stdin with `--api-key-stdin`; never
//! from an argument, which the process list and the shell history keep.
use super::flow::{self, Hooks, Progress};
use super::{PROVIDERS, Provider, Source, browser, callback};
use std::io::{BufRead, IsTerminal, Write};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// Which way in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Method {
    Key,
    Chatgpt,
}

/// Run the subcommand `args` names, or `None` when they name none.
pub fn dispatch(args: &[String]) -> Option<Result<u8, String>> {
    let first = args.first()?.as_str();
    if !matches!(first, "login" | "logout" | "status") {
        return None;
    }
    let project = std::env::current_dir().ok();
    let rest = &args[1..];
    let named = rest
        .iter()
        .find(|word| !word.starts_with('-') && PROVIDERS.iter().any(|p| p.id == word.as_str()));
    let provider = named
        .and_then(|id| PROVIDERS.iter().find(|p| p.id == id.as_str()))
        .copied();
    let source = Source::standard(provider.unwrap_or(super::OPENAI), project);
    let (stdin, stdout) = (std::io::stdin(), std::io::stdout());
    Some(run(
        first,
        rest,
        &source,
        &mut stdin.lock(),
        &mut stdout.lock(),
    ))
}

fn method(rest: &[String]) -> Result<Option<Method>, String> {
    let mut found = None;
    let mut words = rest.iter();
    while let Some(word) = words.next() {
        let given = match word.as_str() {
            "--api-key-stdin" => Some(Method::Key),
            "--method" => match words.next().map(String::as_str) {
                Some("key") => Some(Method::Key),
                Some("chatgpt") => Some(Method::Chatgpt),
                _ => return Err("--method is key or chatgpt".into()),
            },
            _ => None,
        };
        found = given.or(found);
    }
    Ok(found)
}

pub fn run(
    command: &str,
    rest: &[String],
    source: &Source,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<u8, String> {
    let put = |out: &mut dyn Write, text: &str| writeln!(out, "{text}").map_err(|e| e.to_string());
    match command {
        "status" => put(out, &source.status()).map(|()| 0),
        "logout" => {
            let (_, said) = source.sign_out()?;
            put(out, &said)?;
            if rest.iter().any(|word| word == "--forget") {
                source.forget()?;
                put(out, "the next ChatGPT sign-in registers this machine anew")?;
            }
            Ok(0)
        }
        _ => login(rest, source, input, out).map(|()| 0),
    }
}

fn login(
    rest: &[String],
    source: &Source,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<(), String> {
    let chosen = match method(rest)? {
        Some(chosen) => chosen,
        None => ask(source.provider(), input, out)?,
    };
    match chosen {
        Method::Key => {
            let from_stdin =
                rest.iter().any(|w| w == "--api-key-stdin") || !std::io::stdin().is_terminal();
            let text = read_key(from_stdin, input, out)?;
            source.sign_in_key(&text)?;
            writeln!(out, "signed in with an API key").map_err(|e| e.to_string())
        }
        Method::Chatgpt => chatgpt(source, out),
    }
}

fn ask(
    provider: &Provider,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<Method, String> {
    writeln!(
        out,
        "Sign in to {}:\n  1. Continue with ChatGPT (use your ChatGPT plan)\n  2. Use an API key",
        provider.name
    )
    .map_err(|e| e.to_string())?;
    write!(out, "choose 1 or 2: ").map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    input.read_line(&mut line).map_err(|e| e.to_string())?;
    match line.trim() {
        "1" => Ok(Method::Chatgpt),
        "2" => Ok(Method::Key),
        _ => Err("nothing chosen".into()),
    }
}

/// Echo off with `stty` while a key is typed, restored after.
fn read_key(
    from_stdin: bool,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<String, String> {
    let stty = |flag: &str| {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a terminal that cannot be switched is left as it is"
        )]
        let _ = std::process::Command::new("stty").arg(flag).status();
    };
    if !from_stdin {
        write!(out, "API key (input is hidden): ").map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
        stty("-echo");
    }
    let mut line = String::new();
    let read = input.read_line(&mut line);
    if !from_stdin {
        stty("echo");
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a closed or broken output cannot be told about, and the caller goes on"
        )]
        let _ = writeln!(out);
    }
    read.map_err(|e| e.to_string())?;
    Ok(line.trim().to_owned())
}

fn chatgpt(source: &Source, out: &mut dyn Write) -> Result<(), String> {
    let (config, known) = (source.oauth()?, source.known()?);
    let cancel = AtomicBool::new(false);
    let mut say = |progress: Progress| {
        #[expect(
            clippy::let_underscore_must_use,
            reason = "a closed or broken output cannot be told about, and the caller goes on"
        )]
        let _ = {
            let Progress::Url { link, url, opened } = progress;
            let first = if opened {
                "Opening your browser. If it does not open, use this link:"
            } else {
                "Open this link in your browser:"
            };
            writeln!(
                out,
                "{first}\n  {link}\n\nBrowser on another machine? Open this instead, then paste the address it ends on here and press Enter:\n{url}"
            )
        };
    };
    let (to, pasted) = std::sync::mpsc::channel();
    writfold_runtime::threads::spawn(move || {
        let mut line = String::new();
        if std::io::stdin().read_line(&mut line).is_ok_and(|n| n > 0) {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a closed channel means the receiver has gone, and there is no one left to tell"
            )]
            let _ = to.send(line);
        }
    });
    let mut paste = || pasted.try_recv().ok();
    let mut hooks = Hooks {
        say: &mut say,
        cancel: &cancel,
        open: &browser::open,
        timeout: Duration::from_secs(300),
        port: callback::PORT,
        paste: &mut paste,
        now: super::now(),
    };
    let credential = flow::browser(&config, &known, &mut hooks).map_err(|why| {
        if let flow::Failed::NoPlan(client) = &why
            && let Err(also) = source.keep_client(client)
        {
            return also;
        }
        why.to_string()
    })?;
    source.sign_in(&credential)?;
    println!("{}", source.status());
    Ok(())
}

/// For `main`: run a sign-in subcommand when `args` name one.
pub fn main_with(args: &[String]) -> Option<std::process::ExitCode> {
    let done = dispatch(args)?;
    Some(match done {
        Ok(code) => std::process::ExitCode::from(code),
        Err(why) => {
            crate::last_word::say(format_args!("writfold: {why}"));
            std::process::ExitCode::FAILURE
        }
    })
}

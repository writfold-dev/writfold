//! Interactive shell prompts, hidden key entry, and ChatGPT browser flow
//! for [`super`].
use super::super::flow::{self, Hooks, Progress};
use super::super::{Provider, Source, browser, callback};
use super::Method;
use crate::providers::{KIMI_BASE_CHINA, KIMI_BASE_OUTSIDE, ZAI_USAGE_POLICY};
use std::io::{BufRead, Write};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

pub(super) fn print_zai_notice(out: &mut dyn Write) -> Result<(), String> {
    writeln!(
        out,
        "Z.ai limits the Coding Plan to the tools it lists. Writfold is not on that list, \
         and Z.ai says use in other tools may restrict the plan's benefits.\n\
         It is your account and your decision.\n\
         {ZAI_USAGE_POLICY}"
    )
    .map_err(|e| e.to_string())
}

pub(super) fn ask_openai(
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
        "1" => Ok(Method::Plan),
        "2" => Ok(Method::Key),
        _ => Err("nothing chosen".into()),
    }
}

pub(super) fn ask_kimi_place(
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<String, String> {
    writeln!(
        out,
        "Where is your Kimi Code account?\n  1. api.kimi.ai (outside China)\n  2. api.kimi.com (China)"
    )
    .map_err(|e| e.to_string())?;
    write!(out, "choose 1 or 2: ").map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    input.read_line(&mut line).map_err(|e| e.to_string())?;
    match line.trim() {
        "1" => Ok(KIMI_BASE_OUTSIDE.to_owned()),
        "2" => Ok(KIMI_BASE_CHINA.to_owned()),
        _ => Err("nothing chosen".into()),
    }
}

pub(super) fn ask_zai_method(
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<Method, String> {
    writeln!(
        out,
        "Sign in to Z.ai (GLM):\n  1. API key (pay as you go)\n  2. GLM Coding Plan (a note comes first)"
    )
    .map_err(|e| e.to_string())?;
    write!(out, "choose 1 or 2: ").map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    input.read_line(&mut line).map_err(|e| e.to_string())?;
    match line.trim() {
        "1" => Ok(Method::Key),
        "2" => ask_zai_notice(input, out),
        _ => Err("nothing chosen".into()),
    }
}

fn ask_zai_notice(input: &mut dyn BufRead, out: &mut dyn Write) -> Result<Method, String> {
    print_zai_notice(out)?;
    writeln!(
        out,
        "  1. Not now (nothing is changed)\n  2. Use the pay-as-you-go key instead\n  3. Use my plan key anyway"
    )
    .map_err(|e| e.to_string())?;
    write!(out, "choose 1, 2 or 3 [1]: ").map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())?;
    let mut line = String::new();
    input.read_line(&mut line).map_err(|e| e.to_string())?;
    match line.trim() {
        "2" => Ok(Method::Key),
        "3" => Ok(Method::Plan),
        _ => Err("nothing was stored".into()),
    }
}

/// Echo off with `stty` while a key is typed, restored after.
pub(super) fn read_key(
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

pub(super) fn chatgpt(source: &Source, out: &mut dyn Write) -> Result<(), String> {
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
    crate::runtime::spawn_blocking(move || {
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
        now: super::super::now(),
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

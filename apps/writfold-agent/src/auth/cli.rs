//! `writfold login [PROVIDER] [--method plan|key] [--api-key-stdin]`,
//! `writfold logout [PROVIDER] [--forget]`, and `writfold status [PROVIDER]`:
//! the same sign-in as the terminal's `/login`, from a shell (#1204, #1122, #1123).
//! A key is read from the terminal with echo off, or from stdin with
//! `--api-key-stdin`; NEVER from a command-line argument.
mod prompt;

use super::{PROVIDERS, Provider, Source};
use crate::providers::{
    KIMI_BASE_CHINA, KIMI_BASE_OUTSIDE, KIMI_CONSOLE, ZAI_BASE_PAYG, ZAI_BASE_PLAN, by_id,
};
use std::io::{BufRead, IsTerminal, Write};

/// Which sign-in method the operator requested.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Method {
    Key,
    Plan,
}

/// Parsed flags and optional provider from the shell command line.
#[derive(Clone, Debug, Default)]
struct Parsed {
    provider: Option<Provider>,
    method: Option<Method>,
    place: Option<String>,
    api_key_stdin: bool,
    forget: bool,
    plan_rule: bool,
}

const KEY_ARG_REFUSED: &str =
    "a key is never passed as an argument; use --api-key-stdin or enter it at the prompt";

fn provider_list() -> String {
    PROVIDERS
        .iter()
        .map(|row| row.id)
        .collect::<Vec<_>>()
        .join(", ")
}

fn parse_args(command: &str, rest: &[String]) -> Result<Parsed, String> {
    let mut parsed = Parsed::default();
    let mut idx = 0;
    while let Some(word) = rest.get(idx) {
        idx = idx.saturating_add(1);
        match word.as_str() {
            "--api-key-stdin" if command == "login" => {
                parsed.api_key_stdin = true;
            }
            "--i-have-read-the-plan-rule" if command == "login" => {
                parsed.plan_rule = true;
            }
            "--forget" if command == "logout" => {
                parsed.forget = true;
            }
            "--method" if command == "login" => {
                let next = rest.get(idx).map(String::as_str);
                idx = idx.saturating_add(1);
                parsed.method = Some(match next {
                    Some("key") => Method::Key,
                    Some("plan" | "chatgpt") => Method::Plan,
                    _ => return Err("--method is plan or key".to_owned()),
                });
            }
            "--place" if command == "login" => {
                let next = rest.get(idx).map(String::as_str);
                idx = idx.saturating_add(1);
                parsed.place = Some(resolve_place(next)?);
            }
            flag if flag.starts_with('-') => return Err(refuse_flag(flag)),
            word => {
                if parsed.provider.is_some() {
                    return Err(KEY_ARG_REFUSED.to_owned());
                }
                let Some(row) = by_id(word) else {
                    // Never echo the unknown argument: a user may have pasted a key.
                    return Err(format!(
                        "unknown provider (known: {}); {KEY_ARG_REFUSED}",
                        provider_list()
                    ));
                };
                parsed.provider = Some(row);
            }
        }
    }
    Ok(parsed)
}

fn refuse_flag(flag: &str) -> String {
    let lower = flag.to_ascii_lowercase();
    if lower.contains("key") || lower.contains("token") || lower.contains("secret") {
        return KEY_ARG_REFUSED.to_owned();
    }
    format!(
        "unknown option `{}`",
        flag.split('=').next().unwrap_or(flag)
    )
}

fn resolve_place(value: Option<&str>) -> Result<String, String> {
    match value.map(str::to_ascii_lowercase).as_deref() {
        Some("outside" | "global" | "ai" | "api.kimi.ai") => Ok(KIMI_BASE_OUTSIDE.to_owned()),
        Some("china" | "cn" | "com" | "api.kimi.com") => Ok(KIMI_BASE_CHINA.to_owned()),
        _ => Err("--place is outside (api.kimi.ai) or china (api.kimi.com)".to_owned()),
    }
}

/// Run the subcommand `args` names, or `None` when they name none.
pub fn dispatch(args: &[String]) -> Option<Result<u8, String>> {
    let first = args.first()?.as_str();
    if !matches!(first, "login" | "logout" | "status") {
        return None;
    }
    let project = std::env::current_dir().ok();
    let rest = &args[1..];
    let source = Source::standard(super::OPENAI, project);
    let (stdin, stdout) = (std::io::stdin(), std::io::stdout());
    Some(run(
        first,
        rest,
        &source,
        &mut stdin.lock(),
        &mut stdout.lock(),
    ))
}

pub fn run(
    command: &str,
    rest: &[String],
    source: &Source,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<u8, String> {
    let parsed = parse_args(command, rest)?;
    match command {
        "status" => run_status(parsed.provider, source, out).map(|()| 0),
        "logout" => run_logout(&parsed, source, out).map(|()| 0),
        _ => run_login(&parsed, source, input, out).map(|()| 0),
    }
}

fn run_status(
    provider: Option<Provider>,
    source: &Source,
    out: &mut dyn Write,
) -> Result<(), String> {
    if let Some(row) = provider {
        return writeln!(out, "{}", source.of(row).status()).map_err(|e| e.to_string());
    }
    for row in PROVIDERS {
        writeln!(out, "{}", source.of(*row).status()).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn run_logout(parsed: &Parsed, source: &Source, out: &mut dyn Write) -> Result<(), String> {
    let target = parsed
        .provider
        .map_or_else(|| source.clone(), |row| source.of(row));
    let (_, said) = target.sign_out()?;
    writeln!(out, "{said}").map_err(|e| e.to_string())?;
    if parsed.forget {
        target.forget()?;
        writeln!(out, "the next ChatGPT sign-in registers this machine anew")
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn run_login(
    parsed: &Parsed,
    source: &Source,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<(), String> {
    let target = parsed
        .provider
        .map_or_else(|| source.clone(), |row| source.of(row));
    match target.provider().id {
        "kimi" => login_kimi(parsed, &target, input, out),
        "zai" => login_zai(parsed, &target, input, out),
        _ => login_openai(parsed, &target, input, out),
    }
}

fn login_openai(
    parsed: &Parsed,
    source: &Source,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<(), String> {
    let chosen = match parsed.method {
        Some(chosen) => chosen,
        None if parsed.api_key_stdin => Method::Key,
        None => prompt::ask_openai(source.provider(), input, out)?,
    };
    match chosen {
        Method::Key => {
            let from_stdin = parsed.api_key_stdin || !std::io::stdin().is_terminal();
            let text = prompt::read_key(from_stdin, input, out)?;
            source.sign_in_key(&text)?;
            writeln!(out, "signed in with an API key").map_err(|e| e.to_string())
        }
        Method::Plan => prompt::chatgpt(source, out),
    }
}

fn login_kimi(
    parsed: &Parsed,
    source: &Source,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<(), String> {
    if parsed.method == Some(Method::Plan) {
        return Err(format!(
            "Kimi Code signs in with a key from {KIMI_CONSOLE}; use --method key"
        ));
    }
    let from_stdin = parsed.api_key_stdin || !std::io::stdin().is_terminal();
    let base = match &parsed.place {
        Some(base) => base.clone(),
        None if parsed.api_key_stdin => KIMI_BASE_OUTSIDE.to_owned(),
        None => prompt::ask_kimi_place(input, out)?,
    };
    let text = prompt::read_key(from_stdin, input, out)?;
    source.sign_in_key_at(&text, Some(base.clone()), false)?;
    let host = base
        .split_once("://")
        .map_or(base.as_str(), |(_, rest)| rest)
        .split('/')
        .next()
        .unwrap_or(base.as_str());
    writeln!(out, "signed in to Kimi Code ({host})").map_err(|e| e.to_string())
}

fn login_zai(
    parsed: &Parsed,
    source: &Source,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<(), String> {
    let from_stdin = parsed.api_key_stdin || !std::io::stdin().is_terminal();
    let (chosen, accepted_rule) = match parsed.method {
        Some(method) => (method, parsed.plan_rule),
        None if parsed.api_key_stdin => (Method::Key, false),
        None => {
            let method = prompt::ask_zai_method(input, out)?;
            (method, method == Method::Plan)
        }
    };
    match chosen {
        Method::Key => {
            let text = prompt::read_key(from_stdin, input, out)?;
            source.sign_in_key_at(&text, Some(ZAI_BASE_PAYG.to_owned()), false)?;
            writeln!(out, "signed in to Z.ai (GLM) with an API key").map_err(|e| e.to_string())
        }
        Method::Plan => {
            if parsed.method == Some(Method::Plan) {
                prompt::print_zai_notice(out)?;
            }
            if !accepted_rule {
                return Err(
                    "pass --i-have-read-the-plan-rule to store a GLM Coding Plan key, \
                     or use --method key for pay as you go"
                        .to_owned(),
                );
            }
            let text = prompt::read_key(from_stdin, input, out)?;
            source.sign_in_key_at(&text, Some(ZAI_BASE_PLAN.to_owned()), true)?;
            writeln!(out, "signed in to Z.ai (GLM) with a GLM Coding Plan key")
                .map_err(|e| e.to_string())
        }
    }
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

//! Journal format contract version (#1406): apart from the binary version.
//! `writfold-agent journal --contract [--json]` prints what this build writes
//! and reads.
use super::external;
use crate::last_word;
use clap::Parser;
use serde_json::{Value, json};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

/// Contract version written by this build (`session_start` / `resumed`).
pub const WRITE_CONTRACT: u64 = 1;
/// Lowest contract version read by this build (0 = pre-contract journals).
pub const MIN_READ_CONTRACT: u64 = 0;
/// Highest contract version read by this build.
pub const MAX_READ_CONTRACT: u64 = 1;

#[derive(Parser)]
#[command(
    name = "writfold-agent journal",
    about = "Inspect the session journal format contract or append an external line"
)]
struct Options {
    /// Print the journal contract version(s) this build writes and reads.
    #[arg(long)]
    contract: bool,
    /// Print the output as JSON.
    #[arg(long)]
    json: bool,
    /// Idempotently append an external line to FILE under `--id` (#1406).
    #[arg(long, value_name = "FILE", requires_all = ["id", "payload"])]
    append: Option<PathBuf>,
    /// Sender-chosen idempotency ID for `--append`.
    #[arg(long, value_name = "ID")]
    id: Option<String>,
    /// JSON payload (or plain text) for `--append`.
    #[arg(long, value_name = "JSON")]
    payload: Option<String>,
}

/// Handle `writfold-agent journal --contract [--json]` or `--append`, or `None`.
pub fn main_with(args: &[String]) -> Option<ExitCode> {
    let (first, _) = args.split_first()?;
    if first != "journal" {
        return None;
    }
    let options = match Options::try_parse_from(args) {
        Ok(options) => options,
        Err(why) => {
            let code = u8::try_from(why.exit_code()).unwrap_or(2);
            let told = why.print();
            return Some(ExitCode::from(if told.is_err() { 1 } else { code }));
        }
    };
    if let (Some(file), Some(id), Some(raw)) = (&options.append, &options.id, &options.payload) {
        let payload: Value =
            serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.clone()));
        return Some(match external::append_idempotent(file, id, payload) {
            Ok(outcome) => {
                let _ = writeln!(io::stdout().lock(), "{id} {outcome}");
                ExitCode::SUCCESS
            }
            Err(why) => {
                last_word::say(format_args!("writfold: {why}"));
                ExitCode::FAILURE
            }
        });
    }
    if !options.contract {
        last_word::say("usage: writfold journal --contract [--json]");
        return Some(ExitCode::from(2));
    }
    Some(
        match write_contract(options.json, &mut io::stdout().lock()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(why) => {
                last_word::say(format_args!("writfold: {why}"));
                ExitCode::FAILURE
            }
        },
    )
}

pub fn write_contract(as_json: bool, out: &mut impl Write) -> Result<(), String> {
    let line = if as_json {
        json!({
            "writes": WRITE_CONTRACT,
            "reads": {
                "min": MIN_READ_CONTRACT,
                "max": MAX_READ_CONTRACT,
            }
        })
        .to_string()
    } else {
        format!(
            "contract: writes {WRITE_CONTRACT}, reads {MIN_READ_CONTRACT}..={MAX_READ_CONTRACT}"
        )
    };
    writeln!(out, "{line}").map_err(|why| why.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_prints_plain_and_json() -> Result<(), String> {
        let mut plain = Vec::new();
        write_contract(false, &mut plain)?;
        assert_eq!(
            String::from_utf8(plain).map_err(|e| e.to_string())?,
            "contract: writes 1, reads 0..=1\n"
        );
        let mut js = Vec::new();
        write_contract(true, &mut js)?;
        let parsed: serde_json::Value = serde_json::from_slice(&js).map_err(|e| e.to_string())?;
        assert_eq!(parsed["writes"], 1);
        assert_eq!(parsed["reads"]["min"], 0);
        assert_eq!(parsed["reads"]["max"], 1);
        Ok(())
    }
}

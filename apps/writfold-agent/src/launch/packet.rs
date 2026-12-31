//! Printing the plain handover packet (`--once`) for a project KB and run.
use crate::editor;
use std::io::{self, Write};
use std::path::PathBuf;
use writfold_kb::{self as kb, Request, Verb};

pub(super) fn print_packet(root: PathBuf, run: String) -> io::Result<u8> {
    let request = Request {
        verb: Verb::Packet { run: Some(run) },
        kb: Some(root),
        cwd: std::env::current_dir()?,
        budget: kb::DEFAULT_BUDGET,
        cursor: None,
        json: false,
        now: None,
        probe: kb::write::no_probe,
        contain: Default::default(),
    };
    let (text, exit) = match kb::run(&request) {
        Ok(out) => {
            let mut text = out.text;
            for report in out.report.iter().chain(&out.shown) {
                for entry in &report.diagnostics {
                    text.push_str(&format!(
                        "\n{}: {}: {}",
                        entry.file, entry.code, entry.message
                    ));
                }
            }
            if let Some(drawn) = out.drawn {
                text.push('\n');
                text.push_str(&drawn);
            }
            (editor::clean(&text), out.exit)
        }
        Err(error) => (editor::clean(&format!("Core: {error}")), error.exit_code()),
    };
    io::stdout().lock().write_all(text.as_bytes())?;
    Ok(exit)
}

/// Without an operator (`--prompt`), refuse sending to a provider outside the
/// allowed set, naming the allowed providers (#1124).
pub(super) fn check_absent_provider(
    provider_row: crate::providers::Provider,
    loaded: &crate::standings::Settings,
) -> io::Result<()> {
    let default_prov = crate::providers::OPENAI.id;
    let goes = loaded
        .standings
        .rules
        .provider_goes(provider_row.id, default_prov, &[], false);
    if goes != writfold_harness::standings::ProviderGoes::Send {
        let allowed = loaded.standings.rules.allowed_providers(default_prov, &[]);
        return Err(io::Error::other(crate::absent::Refused(format!(
            "sending this project to {} ({}) is not allowed without a person at the terminal · allowed providers: {} · add [hold] send:{} to your harness.toml",
            provider_row.name,
            provider_row.id,
            allowed.join(", "),
            provider_row.id,
        ))));
    }
    Ok(())
}

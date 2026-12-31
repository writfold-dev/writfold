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

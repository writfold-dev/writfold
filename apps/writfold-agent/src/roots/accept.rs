//! The operator's box for a project's tool roots, as a command (#548, #1677).
//! Uses the same deduplicated project-file list the session reads, so every
//! declared list (both the work tree's and the KB's) is offered in turn.
use std::io::{self, BufRead, Write};
use std::path::Path;

/// The operator's one box for each project harness file that declares tool
/// roots (#548, #1677). The answer is stored in the operator's private state,
/// keyed by each list's digest.
pub fn ask(kb: &Path, cwd: &Path) -> io::Result<u8> {
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .ok_or_else(|| io::Error::other("HOME is not set"))?;
    let files = super::project_files(cwd, kb);
    let tree = std::fs::canonicalize(cwd)?;
    let mut offered = 0_usize;
    let mut refused_any = false;
    for file in &files {
        let Some(text) = super::file_text(file).map_err(io::Error::other)? else {
            continue;
        };
        let declared = super::parse(&text)
            .map_err(|why| io::Error::other(format!("{}: {why}", file.display())))?;
        if declared.is_empty() {
            continue;
        }
        offered = offered.saturating_add(1);
        let bound = super::Roots::resolve(&declared, &home, &tree).map_err(io::Error::other)?;
        let mut out = io::stdout().lock();
        writeln!(
            out,
            "{} declares these read-only tool roots:",
            file.display()
        )?;
        for root in &bound.bind {
            writeln!(out, "  {}", root.display())?;
        }
        for name in &declared.env {
            writeln!(out, "  passes {name}")?;
        }
        writeln!(
            out,
            "{} credential file(s) inside them read as empty. Accept, for this list only? [y/N]",
            bound.masked.len()
        )?;
        out.flush()?;
        let mut answer = String::new();
        io::stdin().lock().read_line(&mut answer)?;
        if answer.trim().eq_ignore_ascii_case("y") {
            super::accept(&home, &declared.digest())?;
            writeln!(out, "accepted; a changed list asks again")?;
        } else {
            writeln!(out, "not accepted; nothing is bound")?;
            refused_any = true;
        }
    }
    if offered == 0 {
        return Err(io::Error::other(format!(
            "no tool roots declared in {}",
            files
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(" or ")
        )));
    }
    if refused_any { Ok(1) } else { Ok(0) }
}

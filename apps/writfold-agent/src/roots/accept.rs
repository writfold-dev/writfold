//! The operator's box for a project's tool roots, as a command (#548).
use std::io::{self, Write};

/// The operator's one box for a project's tool roots (#548): the list as
/// it resolves on this machine, and one question. The answer is the
/// operator's private state, keyed by the list's digest.
pub fn ask(kb: &std::path::Path, cwd: &std::path::Path) -> io::Result<u8> {
    use std::io::BufRead;
    let home = std::env::var_os("HOME")
        .map(std::path::PathBuf::from)
        .ok_or_else(|| io::Error::other("HOME is not set"))?;
    let file = cwd.join(".writfold/harness.toml");
    let file = if file.is_file() {
        file
    } else {
        kb.join(".writfold/harness.toml")
    };
    let text = writfold_runtime::fs::read_file_to_string(&file)
        .map_err(|why| io::Error::other(format!("{}: {why}", file.display())))?;
    let declared = super::parse(&text).map_err(io::Error::other)?;
    let tree = std::fs::canonicalize(cwd)?;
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
        Ok(0)
    } else {
        writeln!(out, "not accepted; nothing is bound")?;
        Ok(1)
    }
}

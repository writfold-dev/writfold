#![forbid(unsafe_code)]

mod measure;

// Linked for what it defines, C's `malloc`, `free`, `calloc`, `realloc` and
// `posix_memalign` (#1211); nothing here names an item of it. The released
// binary is checked for it by `scripts/release build`.
#[cfg(target_env = "musl")]
use tikv_jemallocator as _;

use std::{
    env,
    ffi::OsStr,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

/// The license notices of what the three released binaries link (#1275).
const NOTICES: &str = include_str!("../../../THIRD-PARTY-NOTICES");

/// `writfold`: `kb` takes the rest of the line as its own arguments (it
/// parses them itself); clap handles `--help`, `--version`
/// and a mistyped command (#55).
#[derive(clap::Parser)]
#[command(
    name = "writfold",
    version = writfold_app::VERSION,
    about = "Git-native project continuity for agents",
    after_help = "With no arguments: the harness (writfold-agent). `writfold --resume [ID]` goes on with an earlier session. `writfold --licenses` prints the licenses of the software it contains.",
    disable_help_subcommand = true
)]
struct Cli {
    #[command(subcommand)]
    command: Top,
}

#[derive(clap::Subcommand)]
enum Top {
    /// brief, why, find, impact, resume, checkpoint, record … and the Claude
    /// Code plugin hooks (writfold kb hook <event>); see: writfold kb help
    #[command(disable_help_flag = true)]
    Kb {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true, num_args = 0..)]
        args: Vec<String>,
    },
}

fn main() -> ExitCode {
    let Some(all) = env::args_os()
        .map(|a| a.into_string().ok())
        .collect::<Option<Vec<String>>>()
    else {
        return failure("arguments must be valid UTF-8");
    };
    // Every other word is Core's: `writfold-agent` has the harness's options.
    let rest = all.get(1..).unwrap_or_default();
    if rest == ["--licenses"] {
        return match io::stdout().lock().write_all(NOTICES.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }
    if rest.first().is_none_or(|first| first == "--resume") {
        return launch(rest);
    }
    match <Cli as clap::Parser>::try_parse_from(&all) {
        Ok(Cli {
            command: Top::Kb { args },
        }) => kb(&args),
        Err(error) => {
            let (text, code) = match error.kind() {
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion => {
                    (error.render(), 0)
                }
                _ => (error.render(), 1),
            };
            let colour = env::var_os("NO_COLOR").is_none() && io::stderr().is_terminal();
            let text = match colour {
                true => text.ansi().to_string(),
                false => text.to_string(),
            };
            let written = match code {
                0 => write!(io::stdout().lock(), "{text}"),
                _ => write!(io::stderr().lock(), "{text}"),
            };
            match (written, code) {
                (Ok(()), 0) => ExitCode::SUCCESS,
                _ => ExitCode::FAILURE,
            }
        }
    }
}

/// Where the harness is installed: next to this executable, then on `PATH`.
fn agent_path(own_dir: Option<&Path>, path: Option<&OsStr>) -> Option<PathBuf> {
    let name = format!("writfold-agent{}", env::consts::EXE_SUFFIX);
    own_dir
        .map(Path::to_path_buf)
        .into_iter()
        .chain(path.into_iter().flat_map(env::split_paths))
        .map(|dir| dir.join(&name))
        .find(|file| file.is_file())
}

const INSTALL: &str =
    "install the harness with: curl -fsSL https://writfold.dev/install.sh | sh -s -- --agent";

/// Plain `writfold` and `writfold --resume` start the harness; the Core CLI does not depend on it.
fn launch(args: &[String]) -> ExitCode {
    let own = env::current_exe().ok();
    let found = agent_path(
        own.as_deref().and_then(Path::parent),
        env::var_os("PATH").as_deref(),
    );
    let Some(agent) = found else {
        let help = <Cli as clap::CommandFactory>::command().render_help();
        #[expect(
            clippy::let_underscore_must_use,
            reason = "stderr itself failed; nowhere to report"
        )]
        let _ = write!(io::stderr().lock(), "{help}\n{INSTALL}\n");
        return ExitCode::FAILURE;
    };
    let mut command = std::process::Command::new(&agent);
    command.args(args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        failure(&format!(
            "cannot start {}: {}",
            agent.display(),
            command.exec()
        ))
    }
    #[cfg(not(unix))]
    match command.status() {
        Ok(status) => ExitCode::from(u8::try_from(status.code().unwrap_or(1)).unwrap_or(1)),
        Err(error) => failure(&format!("cannot start {}: {error}", agent.display())),
    }
}

/// `kb` has its own branch: it exits 0, 2 (partial, unknown or stale),
/// 3 (refused) or 1 (error).
fn kb(args: &[String]) -> ExitCode {
    let cwd = match env::current_dir() {
        Ok(cwd) => cwd,
        Err(error) => return failure(&format!("working directory: {error}")),
    };
    let plain = env::var_os("NO_COLOR").is_some() || env::var("TERM").is_ok_and(|t| t == "dumb");
    let style = |terminal: bool| writfold_app::kb::Style {
        colour: terminal && !plain,
        width: match terminal {
            true => measure::columns().unwrap_or(100).max(40),
            false => 100,
        },
        cell: measure::cell,
    };
    let styles = writfold_app::kb::Styles {
        stdout: style(io::stdout().is_terminal()),
        stderr: style(io::stderr().is_terminal()),
    };
    let outcome = writfold_app::kb::main_styled(args, cwd, &styles);
    #[expect(
        clippy::let_underscore_must_use,
        reason = "exiting; no channel is left to report to"
    )]
    let _ = io::stdout().lock().write_all(outcome.stdout.as_bytes());
    #[expect(
        clippy::let_underscore_must_use,
        reason = "exiting; no channel is left to report to"
    )]
    let _ = io::stderr().lock().write_all(outcome.stderr.as_bytes());
    ExitCode::from(outcome.code)
}

fn failure(message: &str) -> ExitCode {
    #[expect(
        clippy::let_underscore_must_use,
        reason = "stderr itself failed; nowhere to report"
    )]
    let _ = writeln!(io::stderr().lock(), "writfold: {message}");
    ExitCode::FAILURE
}

#[cfg(test)]
#[path = "../tests/scratch/mod.rs"]
mod scratch;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_is_found_beside_us_then_on_the_path() -> Result<(), Box<dyn std::error::Error>> {
        let root = crate::scratch::Dir::new("launch-found")?;
        let (own, other) = (root.join("own"), root.join("other"));
        std::fs::create_dir_all(&own)?;
        std::fs::create_dir_all(&other)?;
        assert_eq!(agent_path(Some(&own), Some(other.as_os_str())), None);
        let name = format!("writfold-agent{}", env::consts::EXE_SUFFIX);
        std::fs::write(other.join(&name), "")?;
        assert_eq!(
            agent_path(Some(&own), Some(other.as_os_str())),
            Some(other.join(&name))
        );
        std::fs::write(own.join(&name), "")?;
        assert_eq!(
            agent_path(Some(&own), Some(other.as_os_str())),
            Some(own.join(&name))
        );
        Ok(())
    }
}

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

/// What `writfold --help` says: what it is and what to type (#1153).
const HELP: &str = "\
Writfold: a coding agent for the terminal, with project memory in Git.

  writfold                            a session in this project
  writfold login | logout | status    your sign-in
  writfold sessions count             what your sessions cost and waste
  writfold trees list | rm ID         children's trees that were kept
  writfold kb VERB                    the project memory; writfold kb help

  writfold --resume [ID]              go on with an earlier session
  writfold help session               the session's options
  writfold --version | --licenses
";

/// `writfold`: the session's words go to the agent ([`session_words`]); `kb`
/// takes the rest of the line as its own arguments (it parses them itself);
/// clap handles `--help`, `--version` and a mistyped command (#55).
#[derive(clap::Parser)]
#[command(
    name = "writfold",
    version = writfold_app::VERSION,
    about = "A coding agent for the terminal, with project memory in Git",
    override_help = HELP,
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

#[tauten::startup]
fn main() -> ExitCode {
    let Some(all) = env::args_os()
        .map(|a| a.into_string().ok())
        .collect::<Option<Vec<String>>>()
    else {
        return failure("arguments must be valid UTF-8");
    };
    let rest = all.get(1..).unwrap_or_default();
    if rest == ["--licenses"] {
        return match io::stdout().lock().write_all(NOTICES.as_bytes()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(_) => ExitCode::FAILURE,
        };
    }
    if let Some(words) = session_words(rest) {
        return launch(&words);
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

/// The words the agent is started with, when this line is the session's: no
/// word, a sign-in verb, or an option that is not clap's here. `help session`
/// asks the agent for its options. Every other line is Core's.
fn session_words(rest: &[String]) -> Option<Vec<String>> {
    let Some(first) = rest.first() else {
        return Some(Vec::new());
    };
    let passed = matches!(
        first.as_str(),
        "login" | "logout" | "status" | "sessions" | "trees"
    ) || (first.starts_with("--")
        && !matches!(first.as_str(), "--help" | "--version"));
    if passed {
        return Some(rest.to_vec());
    }
    (rest == ["help", "session"]).then(|| vec!["--help".to_owned()])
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

const CORE_ALONE: &str = "\
writfold: this is Writfold Core alone: the coding agent is not installed.
writfold: add it with: curl -fsSL https://writfold.dev/install.sh | sh
";

/// Start the harness, under the name `writfold` so that its usage and errors
/// say what the operator typed; the Core CLI does not depend on it.
#[tauten::startup]
fn launch(args: &[String]) -> ExitCode {
    let own = env::current_exe().ok();
    let Some(agent) = agent_path(
        own.as_deref().and_then(Path::parent),
        env::var_os("PATH").as_deref(),
    ) else {
        #[expect(clippy::let_underscore_must_use, reason = "stderr failed")]
        let _ = io::stderr().lock().write_all(CORE_ALONE.as_bytes());
        return ExitCode::FAILURE;
    };
    let program = agent.to_string_lossy();
    if !tauten::cap::Subprocess::allow([program.as_ref()]).is_allowed(program.as_ref()) {
        return failure(&format!("program not allowed: {}", agent.display()));
    }
    let mut command = std::process::Command::new(&agent);
    command.args(args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.arg0("writfold");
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
    fn the_sessions_words_go_to_the_agent_and_cores_stay() {
        let words =
            |line: &str| -> Vec<String> { line.split_whitespace().map(str::to_owned).collect() };
        for line in [
            "",
            "--resume",
            "--resume s-1",
            "--model-id x",
            "login",
            "logout --forget",
            "status openai",
            "trees rm s-1-2 --yes",
            "--accept-tool-roots",
        ] {
            assert_eq!(session_words(&words(line)), Some(words(line)), "{line}");
        }
        assert_eq!(session_words(&words("help session")), Some(words("--help")));
        for line in ["kb why x", "kbb", "--help", "--version", "-h", "-V", "help"] {
            assert_eq!(session_words(&words(line)), None, "{line}");
        }
    }

    #[test]
    fn the_help_fits_a_screen_and_names_what_to_type() {
        let help = <Cli as clap::CommandFactory>::command()
            .render_help()
            .to_string();
        assert!(help.lines().count() <= 24, "{help}");
        assert!(help.lines().all(|row| row.len() <= 80), "{help}");
        for said in ["writfold ", "writfold login", "writfold kb"] {
            assert!(help.contains(said), "{said}: {help}");
        }
    }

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

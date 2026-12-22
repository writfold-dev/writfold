//! Open the sign-in address in a browser, when one can be found. The
//! commands tried are a pure function of the host (`candidates`), so they
//! are tested without starting anything.
use std::process::{Command, Stdio};

/// The host's facts that decide the commands.
pub struct Host {
    pub macos: bool,
    pub wsl: bool,
    pub display: bool,
}

impl Host {
    pub fn detect() -> Self {
        let set = |name| std::env::var_os(name).is_some_and(|v| !v.is_empty());
        Host {
            macos: cfg!(target_os = "macos"),
            wsl: set("WSL_DISTRO_NAME") || set("WSL_INTEROP"),
            display: set("DISPLAY") || set("WAYLAND_DISPLAY"),
        }
    }
}

/// The commands to try, in order, each as a program and its arguments.
pub fn candidates(host: &Host, url: &str) -> Vec<Vec<String>> {
    let one = |parts: &[&str]| {
        parts
            .iter()
            .map(|part| (*part).to_owned())
            .collect::<Vec<_>>()
    };
    if host.macos {
        return vec![one(&["open", url])];
    }
    let mut all = Vec::new();
    if host.wsl {
        all.push(one(&["wslview", url]));
        // Not `cmd.exe /c start`: it ends the address at its first `&`.
        for program in ["rundll32.exe", "/mnt/c/Windows/System32/rundll32.exe"] {
            all.push(one(&[program, "url.dll,FileProtocolHandler", url]));
        }
    }
    if host.display {
        all.push(one(&["xdg-open", url]));
    }
    all
}

/// Whether a browser was started.
pub fn open(url: &str) -> bool {
    candidates(&Host::detect(), url).iter().any(|parts| {
        let Some((program, args)) = parts.split_first() else {
            return false;
        };
        Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_commands_follow_the_host_and_a_bare_terminal_has_none() {
        let url = "https://x.invalid/a?b=c";
        let host = |macos, wsl, display| Host {
            macos,
            wsl,
            display,
        };
        assert_eq!(candidates(&host(true, false, false), url)[0][0], "open");
        let wsl = candidates(&host(false, true, false), "https://x.invalid/a?b=c&d=e");
        assert_eq!(wsl[0][0], "wslview");
        assert!(
            wsl.iter().all(|parts| parts[0] != "cmd.exe"
                && parts.last().is_some_and(|url| url.ends_with("&d=e"))),
            "{wsl:?}"
        );
        assert_eq!(candidates(&host(false, false, true), url)[0][0], "xdg-open");
        assert!(candidates(&host(false, false, false), url).is_empty());
    }
}

//! The system clipboard, for what is selected on the full screen (#873).
//! The text goes to the first program of this machine that takes it, else to
//! the terminal itself (OSC 52), which is also the way over SSH. It is given
//! on standard input: never an argument, which other users could read.
use std::{
    io::Write,
    process::{Command, Stdio},
};

/// The most bytes a terminal is asked to take through OSC 52.
const OSC_LIMIT: usize = 74_994;

/// Reads UTF-8 whatever the console's code page is.
const POWERSHELL: &str = "$in = [Console]::OpenStandardInput(); \
    $r = New-Object IO.StreamReader($in, [Text.Encoding]::UTF8); \
    Set-Clipboard -Value $r.ReadToEnd()";

/// One way to the clipboard.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Way {
    Program(&'static str, &'static [&'static str]),
    Terminal,
}

/// The ways to try, best first, from what the environment says.
pub fn ways(var: impl Fn(&str) -> bool, mac: bool) -> Vec<Way> {
    let mut out = Vec::new();
    // A program here would fill the clipboard of the far machine.
    let far = var("SSH_CONNECTION") || var("SSH_TTY");
    if !far {
        if mac {
            out.push(Way::Program("pbcopy", &[]));
        }
        if var("WSL_DISTRO_NAME") {
            let args = &["-NoProfile", "-NonInteractive", "-Command", POWERSHELL];
            out.push(Way::Program("powershell.exe", args));
        }
        if var("WAYLAND_DISPLAY") {
            out.push(Way::Program("wl-copy", &[]));
        }
        if var("DISPLAY") {
            out.push(Way::Program("xclip", &["-selection", "clipboard"]));
            out.push(Way::Program("xsel", &["--clipboard", "--input"]));
        }
    }
    if var("TMUX") {
        // `-w` passes it on to the terminal tmux runs in.
        out.push(Way::Program("tmux", &["load-buffer", "-w", "-"]));
    }
    out.push(Way::Terminal);
    out
}

/// Give `text` to a program. False when it is not there or fails.
fn give((program, args): (&str, &[&str]), text: &str) -> bool {
    let child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    let wrote = (child.stdin.take()).is_some_and(|mut to| to.write_all(text.as_bytes()).is_ok());
    child.wait().is_ok_and(|status| status.success()) && wrote
}

/// Copy `text`: `None` when a program took it, else the bytes for the
/// terminal, or why it cannot be copied. It waits for the program, so it runs
/// on a thread of its own.
pub fn copy(ways: &[Way], text: &str) -> Result<Option<String>, String> {
    for way in ways {
        match way {
            Way::Program(program, args) if give((program, args), text) => return Ok(None),
            Way::Program(..) => {}
            Way::Terminal => return osc(text).map(Some),
        }
    }
    Err("no program to copy with".to_owned())
}

/// The sequence that asks the terminal to hold `text`.
fn osc(text: &str) -> Result<String, String> {
    // The standard alphabet, padded.
    let mut coded = crate::auth::b64::encode(text.as_bytes())
        .replace('-', "+")
        .replace('_', "/");
    while !coded.len().is_multiple_of(4) {
        coded.push('=');
    }
    if coded.len() > OSC_LIMIT {
        return Err("too long for the terminal's clipboard".to_owned());
    }
    Ok(format!("\x1b]52;c;{coded}\x07"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(set: &[&str], mac: bool) -> Vec<&'static str> {
        (ways(|name| set.contains(&name), mac).into_iter())
            .map(|way| match way {
                Way::Program(name, _) => name,
                Way::Terminal => "terminal",
            })
            .collect()
    }

    #[test]
    fn the_nearest_clipboard_is_tried_first_and_the_terminal_last() {
        assert_eq!(names(&[], false), ["terminal"]);
        assert_eq!(names(&[], true), ["pbcopy", "terminal"]);
        assert_eq!(
            names(&["WSL_DISTRO_NAME", "DISPLAY", "TMUX"], false),
            ["powershell.exe", "xclip", "xsel", "tmux", "terminal"]
        );
        // Over SSH only the terminal reaches the operator's own machine.
        assert_eq!(
            names(&["SSH_TTY", "DISPLAY", "TMUX"], true),
            ["tmux", "terminal"]
        );
    }

    #[test]
    fn a_program_that_fails_or_is_missing_leaves_it_to_the_next() {
        let ways = [
            Way::Program("writfold-no-such-program", &[]),
            Way::Program("false", &[]),
            Way::Terminal,
        ];
        assert_eq!(copy(&ways, "hi"), Ok(Some("\x1b]52;c;aGk=\x07".to_owned())));
        assert_eq!(copy(&[Way::Program("cat", &[])], "hi"), Ok(None));
        assert!(copy(&[Way::Terminal], &"x".repeat(80_000)).is_err());
    }
}

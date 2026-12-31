//! No test here runs a clipboard program of the machine: each fake is `sh`
//! with a script, and `clip.exe` is looked for under a made-up root.
use super::*;
use std::time::Instant;

/// A fake program that runs `script`, with `$0` the file it may write.
fn fake(name: &'static str, script: &str, file: &Path, reads: Reads) -> Program {
    Program {
        name,
        run: "sh".into(),
        args: vec!["-c".into(), script.into(), file.display().to_string()],
        reads,
    }
}

fn gone(name: &'static str) -> Way {
    Way::Program(Program::new(name, &[]).at("/writfold-no-such-folder/no-such-program"))
}

impl Program {
    fn at(mut self, run: &str) -> Self {
        self.run = run.into();
        self
    }
}

fn names(set: &[&str], mac: bool) -> Vec<&'static str> {
    (ways(|name| set.contains(&name), mac, Path::new("clip.exe")).into_iter())
        .map(|way| match way {
            Way::Program(program) | Way::Tmux(program) => program.name,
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
        [
            "clip.exe",
            "powershell.exe",
            "xclip",
            "xsel",
            "tmux",
            "terminal"
        ]
    );
    assert_eq!(names(&["WAYLAND_DISPLAY"], false), ["wl-copy", "terminal"]);
    assert_eq!(names(&["DISPLAY"], false), ["xclip", "xsel", "terminal"]);
    // Over SSH only the terminal reaches the operator's own machine.
    for far in ["SSH_TTY", "SSH_CONNECTION"] {
        assert_eq!(
            names(&[far, "DISPLAY", "WSL_DISTRO_NAME"], true),
            ["terminal"]
        );
        assert_eq!(names(&[far, "TMUX"], false), ["tmux", "terminal"]);
    }
}

#[test]
fn clip_exe_is_found_off_the_path() -> io::Result<()> {
    let root = writfold_runtime::testdir::Dir::new("clip")?;
    let root = root.path();
    let none = std::ffi::OsString::from(root.join("bin"));
    let find = || clip(Some(&none), root);
    assert_eq!(find(), Path::new("clip.exe"), "nowhere: the name is run");
    let system = |mounts: &str| root.join(mounts).join("c/Windows/System32");
    for mounts in ["mnt", "win"] {
        std::fs::create_dir_all(system(mounts))?;
        std::fs::write(system(mounts).join("clip.exe"), "")?;
    }
    assert_eq!(find(), system("mnt").join("clip.exe"));
    std::fs::create_dir_all(root.join("etc"))?;
    let conf = "[network]\nroot = /no\n[automount]\nroot = \"/win/\"\n";
    std::fs::write(root.join("etc/wsl.conf"), conf)?;
    assert_eq!(find(), system("win").join("clip.exe"));
    std::fs::create_dir_all(root.join("bin"))?;
    std::fs::write(root.join("bin/clip.exe"), "")?;
    assert_eq!(find(), Path::new("clip.exe"), "on the path it is named");
    Ok(())
}

/// `clip.exe` gets UTF-16LE behind a byte order mark, the others the text
/// as it is; neither gets it as an argument.
#[test]
fn each_program_reads_the_bytes_it_needs() -> io::Result<()> {
    let folder = writfold_runtime::testdir::Dir::new("clip-bytes")?;
    let file = folder.path().join("got");
    let text = "é 你 🦀";
    let utf16 = [
        0xff, 0xfe, 0xe9, 0x00, 0x20, 0x00, 0x60, 0x4f, 0x20, 0x00, 0x3e, 0xd8, 0x80, 0xdd,
    ];
    for (reads, want) in [(Reads::Utf16, &utf16[..]), (Reads::Utf8, text.as_bytes())] {
        let program = fake("clip.exe", "cat > \"$0\"", &file, reads);
        assert!(program.args.iter().all(|arg| !arg.contains('é')));
        let went = copy(&[Way::Program(program), Way::Terminal], text);
        assert_eq!(went, Went::Taken("clip.exe"));
        assert_eq!(std::fs::read(&file)?, want);
    }
    let real = &ways(|name| name == "WSL_DISTRO_NAME", false, Path::new("x"))[0];
    assert!(matches!(real, Way::Program(clip) if clip.reads == Reads::Utf16));
    Ok(())
}

/// `sent` only when no program took the text and the terminal was asked;
/// `taken` only after a program ended well; one that fails is said, and the
/// terminal is not asked.
#[test]
fn the_terminal_is_asked_only_where_there_is_no_program() {
    let none = Path::new("-");
    let takes = || Way::Program(fake("xsel", "cat >/dev/null", none, Reads::Utf8));
    let fails = || {
        let script = "cat >/dev/null; echo 'xclip: Error: no display' >&2; echo two >&2; exit 1";
        Way::Program(fake("xclip", script, none, Reads::Utf8))
    };
    let osc = Went::Sent(Some("\x1b]52;c;aGk=\x07".to_owned()));
    let to = |ways: &[Way]| copy(ways, "hi");
    assert_eq!(to(&[Way::Terminal]), osc);
    assert_eq!(to(&[gone("wl-copy"), Way::Terminal]), osc);
    assert_eq!(to(&[takes(), Way::Terminal]), Went::Taken("xsel"));
    let why = "xclip: Error: no display".to_owned();
    assert_eq!(to(&[fails(), Way::Terminal]), Went::Failed(why));
    assert_eq!(to(&[fails(), takes()]), Went::Taken("xsel"));
    let tmux = |script| Way::Tmux(fake("tmux", script, none, Reads::Utf8));
    assert_eq!(to(&[tmux("cat >/dev/null")]), Went::Sent(None));
    assert_eq!(to(&[tmux("exit 1"), Way::Terminal]), osc);
    let silent = Way::Program(fake("xsel", "cat >/dev/null; exit 3", none, Reads::Utf8));
    assert_eq!(
        to(&[silent]),
        Went::Failed("xsel: exit status: 3".to_owned())
    );
    assert_eq!(
        copy(&[Way::Terminal], &"x".repeat(80_000)),
        Went::Failed(
            "no clipboard program was found, and 80 KB is too much to send to the terminal"
                .to_owned()
        )
    );
}

#[test]
fn a_program_that_does_not_end_is_ended_and_said() {
    let none = Path::new("-");
    let slow = Way::Program(fake("xclip", "exec sleep 30", none, Reads::Utf8));
    let began = Instant::now();
    let long = "x".repeat(1_000_000);
    let went = copy_within(&[slow, Way::Terminal], &long, Duration::from_secs(1));
    assert_eq!(went, Went::Failed("xclip: did not end in 1 s".to_owned()));
    assert!(began.elapsed() < Duration::from_secs(20));
    // One that ends well without reading is not believed.
    let deaf = Way::Program(fake("xsel", "exit 0", none, Reads::Utf8));
    let want = Went::Failed("xsel: did not read the text".to_owned());
    assert_eq!(copy(&[deaf], &long), want);
}

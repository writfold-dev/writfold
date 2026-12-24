//! One plain argv runs without a shell (#547). The parser is tested, not
//! proved: a string it accepts splits, under `sh`, into the same words.
use super::*;
use std::os::unix::fs::PermissionsExt;
use writfold_harness::argv::words;

fn lcg(seed: &mut u64) -> u64 {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    *seed >> 33
}

/// A program that prints each argument it gets, NUL-ended.
fn printer(name: &str) -> Result<Dir, String> {
    let dir = Dir::new(&format!("argv-{name}")).map_err(|e| e.to_string())?;
    let file = dir.join("prog");
    std::fs::write(
        &file,
        "#!/bin/sh\nfor a in \"$@\"; do printf '%s\\0' \"$a\"; done\n",
    )
    .map_err(|e| e.to_string())?;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    Ok(dir)
}

#[test]
fn a_string_the_parser_accepts_splits_into_the_same_words_under_sh() -> TestResult {
    let dir = printer("prop")?;
    let plain: Vec<char> = "ab1-_=./:@,+%^ ABz9  ".chars().collect();
    let special: Vec<char> = "\t*?[]{}~#!$`'\"\\|&;<>()\n".chars().collect();
    let (mut seed, mut accepted) = (7_u64, 0_usize);
    for _ in 0..600 {
        let length = 1 + usize::try_from(lcg(&mut seed) % 14).map_err(|e| e.to_string())?;
        let rest: String = (0..length)
            .map(|_| {
                let pick = usize::try_from(lcg(&mut seed)).unwrap_or(0);
                // One letter in eight is something a shell reads.
                if pick % 8 == 0 {
                    special[(pick / 8) % special.len()]
                } else {
                    plain[(pick / 8) % plain.len()]
                }
            })
            .collect();
        let line = format!("prog {rest}");
        let Some(expected) = words(&line) else {
            continue;
        };
        accepted += 1;
        let out = std::process::Command::new("sh")
            .arg("-c")
            .arg(&line)
            .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
            .output()
            .map_err(|e| e.to_string())?;
        let got: Vec<String> = String::from_utf8_lossy(&out.stdout)
            .split('\0')
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect();
        assert_eq!(got, expected[1..], "{line:?}");
    }
    assert!(
        accepted > 100,
        "the generator reached few plain lines: {accepted}"
    );
    Ok(())
}

#[test]
fn the_first_word_only_a_shell_knows_is_not_a_program() {
    for line in [
        "FOO=1 prog",
        "cd /tmp",
        "exit 2",
        "time prog",
        "if prog",
        "export A",
    ] {
        assert_eq!(words(line), None, "{line}");
    }
}

/// The program is the words themselves, or `sh -c line`, as the last
/// arguments the sandbox is given.
#[test]
fn a_plain_argv_is_given_to_the_sandbox_as_words_and_anything_else_to_sh() {
    let tail = |program: sandbox::Program<'_>| {
        let tree = std::env::temp_dir();
        let command = sandbox::command(
            &tree,
            &tree,
            program,
            (false, false),
            (
                &sandbox::Folders::default(),
                &crate::roots::Roots::default(),
            ),
            "s1",
        );
        let all: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        all[all.len() - 3..].to_vec()
    };
    let plain = vec![
        "no-such-program".to_owned(),
        "push".to_owned(),
        "origin".to_owned(),
    ];
    assert_eq!(tail(sandbox::Program::Argv(&plain)), plain);
    assert_eq!(
        tail(sandbox::Program::Shell("git push | cat")),
        ["/bin/sh", "-c", "git push | cat"]
    );
}

#[test]
fn what_runs_is_what_the_words_name() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("plainrun")?;
    // Without a shell the `$` of a word never expands, and with one it does.
    let plain = run.run_given(&call("echo a b", serde_json::json!({})), &mut |_| {});
    assert!(plain.text.starts_with("a b\n"), "{}", plain.text);
    let shell = run.run_given(&call("echo $((1+2))", serde_json::json!({})), &mut |_| {});
    assert!(shell.text.starts_with("3\n"), "{}", shell.text);
    Ok(())
}

/// What `sh` in the sandbox makes of a line written for Bash and this home
/// is said under its result (#1312). Mutant: the note not added.
#[test]
fn a_line_that_failed_for_its_shell_or_home_says_so() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let run = tool("shell")?;
    let line = "[[ -d src ]] && echo yes; ls ~/none";
    let out = run.run_given(&call(line, serde_json::json!({})), &mut |_| {});
    for want in ["read by `sh`, not Bash", "an empty scratch folder"] {
        assert!(out.text.contains(want), "{want}: {}", out.text);
    }
    Ok(())
}

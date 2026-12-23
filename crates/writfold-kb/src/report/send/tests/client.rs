//! The real client's arguments, against a stand-in on disk.
use super::*;
use std::os::unix::fs::PermissionsExt as _;

/// Whatever the operator's `gh` points at, no call takes it from the
/// environment.
#[test]
fn the_client_is_not_handed_another_host() {
    let command = crate::report::Gh::default().command();
    for name in ["GH_HOST", "GH_REPO"] {
        let removed = |(key, value): (&std::ffi::OsStr, Option<&std::ffi::OsStr>)| {
            key == name && value.is_none()
        };
        assert!(command.get_envs().any(removed), "{name}");
    }
}

/// A stand-in `gh` in `dir`: it keeps its arguments and input, and answers
/// `issue list` with `list`.
fn stand_in(
    dir: &Dir,
    list: &str,
) -> std::result::Result<(crate::report::Gh, PathBuf), Box<dyn std::error::Error>> {
    let seen: PathBuf = dir.join("seen");
    std::fs::create_dir_all(&seen)?;
    std::fs::write(seen.join("list"), list)?;
    let program = dir.join("gh");
    let script = format!(
        "#!/bin/sh\ncd '{}'\necho \"$*\" >> calls\ncase \"$1 $2\" in\n  'issue list') cat list;;\n  'issue create') printf '%s' \"$8\" > title; cat > body; echo {AT};;\n  'issue view') python3 -c 'import json; print(json.dumps({{\"title\": open(\"title\").read(), \"body\": open(\"body\").read()}}))';;\n  *) cat list;;\nesac\n",
        seen.display()
    );
    std::fs::write(&program, script)?;
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755))?;
    Ok((
        crate::report::Gh {
            program,
            ..Default::default()
        },
        seen,
    ))
}

/// The real client's arguments, against a stand-in on disk.
#[test]
fn gh_is_asked_for_the_one_tracker_and_reads_the_shown_bytes_from_its_input() -> TestResult {
    let (dir, drafts) = store("gh", &record())?;
    let (mut gh, seen) = stand_in(&dir, "[]")?;
    let deny = no_list();
    let shown = prepare(&drafts, ID, &deny)?;
    let answer = (Some(shown.digest.as_str()), Standing::Ask, &deny);
    let out = send(&drafts, ID, answer, &mut gh)?;
    assert_eq!(
        out,
        Sent::Posted {
            issue: AT.to_owned()
        }
    );
    assert_eq!(std::fs::read_to_string(seen.join("body"))?, shown.body);
    assert_eq!(std::fs::read_to_string(seen.join("title"))?, shown.title);
    let calls = std::fs::read_to_string(seen.join("calls"))?;
    let repo = "github.com/writfold-dev/writfold";
    let mut lines = calls.lines();
    assert_eq!(
        lines.next(),
        Some(
            format!("issue list --repo {repo} --state all --search {ID} in:body --json url,body")
                .as_str()
        )
    );
    let create = lines.next().unwrap_or_default();
    assert!(
        create.starts_with(&format!("issue create --repo {repo} ")),
        "{create}"
    );
    assert!(create.ends_with("--body-file -"), "{create}");
    assert!(gh.signed_in());
    gh.newest(ID).map_err(|why| format!("{why:?}"))?;
    let calls = std::fs::read_to_string(seen.join("calls"))?;
    assert!(
        calls.contains("auth token --hostname github.com\n"),
        "{calls}"
    );
    assert!(
        calls.contains("api --hostname github.com repos/writfold-dev/writfold/issues?state=all"),
        "{calls}"
    );
    assert!(
        !calls
            .lines()
            .any(|call| call.starts_with("api") && call.contains("search"))
    );
    let mut missing = crate::report::Gh {
        program: dir.join("no-such-gh"),
        ..Default::default()
    };
    assert_eq!(missing.find(ID), Err(Unreached::NoClient));
    Ok(())
}

/// A search gives what it likes; only a body that names the fault counts.
#[test]
fn a_hit_that_does_not_hold_the_fingerprint_is_no_match() -> TestResult {
    let (dir, _drafts) = store("hits", &record())?;
    let other = "https://github.com/writfold-dev/writfold/issues/3";
    let elsewhere = "https://github.example/writfold-dev/writfold/issues/4";
    for (list, want) in [
        (
            format!(r#"[{{"url":"{other}","body":"fingerprint: {ID}0"}}]"#),
            None,
        ),
        (format!(r#"[{{"url":"{elsewhere}","body":"{ID}"}}]"#), None),
        (
            format!(
                r#"[{{"url":"{other}","body":"about rows"}},{{"url":"{AT}","body":"fingerprint: {ID}\n"}}]"#
            ),
            Some(AT.to_owned()),
        ),
    ] {
        let (mut gh, _seen) = stand_in(&dir, &list)?;
        assert_eq!(gh.find(ID), Ok(want), "{list}");
    }
    Ok(())
}

//! A program that loads from beside its folder (#1062), on a made-up home.
use super::*;
use crate::roots::{Roots, Shared};
use std::os::unix::fs::PermissionsExt;

/// A made-up home with `PREFIX/bin/NAME`, a script that reads `PREFIX/lib`
/// and says what the loader says when it cannot.
fn made(name: &str) -> Result<(writfold_runtime::testdir::Dir, PathBuf, PathBuf), String> {
    let dir = writfold_runtime::testdir::Dir::new(name).map_err(|e| e.to_string())?;
    let home = std::fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    let prefix = home.join("store/pkg");
    for part in ["bin", "lib"] {
        std::fs::create_dir_all(prefix.join(part)).map_err(|e| e.to_string())?;
    }
    let file = prefix.join("bin/frob");
    let script = format!(
        "#!/bin/sh\ncat {0}/lib/part 2>/dev/null && exit 0\necho 'frob: error while loading shared libraries: libfrob.so: cannot open shared object file: No such file or directory' >&2\nexit 127\n",
        prefix.display()
    );
    std::fs::write(&file, script).map_err(|e| e.to_string())?;
    std::fs::write(prefix.join("lib/part"), "loaded\n").map_err(|e| e.to_string())?;
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    Ok((dir, home, prefix))
}

#[test]
fn a_library_that_is_not_shown_is_named_asked_for_and_then_loaded() -> TestResult {
    if !contained() {
        return Ok(());
    }
    let (_dir, home, prefix) = made("run-library")?;
    let run = tool("library")?;
    // As after a yes given before the lib was looked for: `bin` alone.
    let roots = Roots {
        bind: vec![prefix.join("bin")],
        path: vec![prefix.join("bin")],
        ..Roots::default()
    };
    run.roots.open(roots, Some(home), &run.tree);
    run.roots.present(true);
    let failed = run.run(&call("frob", serde_json::json!({})), &mut |_| {});
    let lib = prefix.join("lib").display().to_string();
    for part in ["could not load libfrob.so", "the operator is being asked"] {
        assert!(failed.text.contains(part), "{}", failed.text);
    }
    assert!(
        !failed.text.contains("did not find a program"),
        "{}",
        failed.text
    );
    let question = run.roots.ask_about(CallId(1)).ok_or("asked")?;
    assert!(
        question.text.contains("loads from ~/store/pkg/lib"),
        "{}",
        question.text
    );
    run.roots.answer(&question.text, "Yes");
    assert!(
        run.roots
            .now()
            .bind
            .iter()
            .any(|f| f.display().to_string() == lib)
    );
    let ran = run.run(&call("frob", serde_json::json!({})), &mut |_| {});
    assert!(ran.text.contains("loaded"), "{}", ran.text);
    Ok(())
}

#[test]
fn a_loader_line_for_no_program_of_home_asks_nothing() {
    let shared = Shared::default();
    let text =
        "x\n/usr/bin/nothing-here: error while loading shared libraries: liby.so: cannot open";
    let found = barred::unloaded(text);
    assert_eq!(found, Some(("nothing-here", "liby.so")));
    let note = found.map(|found| barred::library(CallId(1), found, &shared));
    assert_eq!(note.as_deref(), Some(""));
    assert!(shared.ask_about(CallId(1)).is_none());
}

/// Build `PREFIX/bin/frob`, a real program that loads `PREFIX/lib/libfrob.so`
/// through `$ORIGIN/../lib`. False where no compiler here links.
fn compiled(prefix: &std::path::Path) -> Result<bool, String> {
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    // A toolchain that brings its own C compiler brings it beside itself.
    let own = sandbox::find("rustc", &path_of_caller())
        .and_then(|file| std::fs::canonicalize(file).ok())
        .map(|file| file.with_file_name("cc"))
        .filter(|cc| cc.exists());
    let source = |name: &str, text: &str| {
        let file = prefix.join(name);
        std::fs::write(&file, text).map(|()| file)
    };
    let lib = source(
        "frob.rs",
        "#[unsafe(no_mangle)]\npub extern \"C\" fn part() -> i32 { 7 }\n",
    )
    .map_err(|e| e.to_string())?;
    let main = source(
        "main.rs",
        "#[link(name = \"frob\")]\nunsafe extern \"C\" { safe fn part() -> i32; }\nfn main() { println!(\"loaded {}\", part()) }\n",
    )
    .map_err(|e| e.to_string())?;
    let build = |args: &[&std::ffi::OsStr]| {
        let mut command = std::process::Command::new(&rustc);
        command.args(["--edition", "2024"]).args(args);
        if let Some(cc) = &own {
            command.arg(format!("-Clinker={}", cc.display()));
        }
        command.output().is_ok_and(|out| out.status.success())
    };
    let so = prefix.join("lib/libfrob.so");
    let bin = prefix.join("bin/frob");
    let from = format!("-Lnative={}", prefix.join("lib").display());
    Ok(build(&[
        "--crate-type=cdylib".as_ref(),
        "--crate-name=frob".as_ref(),
        "-o".as_ref(),
        so.as_os_str(),
        lib.as_os_str(),
    ]) && build(&[
        from.as_ref(),
        "-Clink-arg=-Wl,-rpath,$ORIGIN/../lib".as_ref(),
        "-o".as_ref(),
        bin.as_os_str(),
        main.as_os_str(),
    ]))
}

fn path_of_caller() -> Vec<PathBuf> {
    let own = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&own).collect()
}

#[test]
fn a_real_elf_program_with_an_origin_runpath_loads_after_one_yes() -> TestResult {
    let (_dir, home, prefix) = made("run-elf")?;
    if !contained() {
        return Ok(());
    }
    if !compiled(&prefix)? {
        eprintln!("a_real_elf_program_with_an_origin_runpath skipped: no compiler here links");
        return Ok(());
    }
    let run = tool("elf")?;
    let roots = Roots {
        bind: vec![prefix.join("bin")],
        path: vec![prefix.join("bin")],
        ..Roots::default()
    };
    run.roots.open(roots, Some(home), &run.tree);
    run.roots.present(true);
    let failed = run.run(&call("frob", serde_json::json!({})), &mut |_| {});
    assert!(
        failed.text.contains("could not load libfrob.so"),
        "{}",
        failed.text
    );
    let question = run.roots.ask_about(CallId(1)).ok_or("asked")?;
    run.roots.answer(&question.text, "Yes");
    let ran = run.run(&call("frob", serde_json::json!({})), &mut |_| {});
    assert!(ran.text.contains("loaded 7"), "{}", ran.text);
    Ok(())
}

#[test]
fn an_npm_whose_own_files_are_not_shown_says_so_in_one_line() -> TestResult {
    let (_dir, home, _) = made("run-npm")?;
    let lib = home.join("node/lib");
    let npm = lib.join("node_modules/npm/bin/npm-cli.js");
    let bin = home.join("node/bin");
    for folder in [npm.parent().ok_or("parent")?, &bin] {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    std::fs::write(&npm, "").map_err(|e| e.to_string())?;
    std::fs::set_permissions(&npm, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| e.to_string())?;
    std::os::unix::fs::symlink(&npm, bin.join("npm")).map_err(|e| e.to_string())?;
    let mut roots = Roots {
        bind: vec![bin.clone()],
        path: vec![bin],
        ..Roots::default()
    };
    let words = ["npm".to_owned(), "test".to_owned()];
    let said = barred::no_npm(Some(&words), &roots, Some(&home));
    let line = "\nnote: npm cannot run here yet: it needs files in ~/node/lib, which is not shown to commands (writfold-dev/writfold#1112)\n";
    assert_eq!(said, line);
    roots.bind.push(lib);
    assert_eq!(barred::no_npm(Some(&words), &roots, Some(&home)), "");
    Ok(())
}

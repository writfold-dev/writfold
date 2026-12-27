//! A usage error teaches (#396): with a verb named, the message is
//! followed by that verb's own usage lines as `next:`; with none, the
//! pointer to `writfold kb help` stays. Exit 1, stderr only, every shape.
use writfold_app::kb::main;

fn run(line: &str) -> (String, String, u8) {
    let args: Vec<String> = line.split(' ').map(str::to_owned).collect();
    let out = main(&args, std::env::temp_dir());
    (out.stdout, out.stderr, out.code)
}

#[test]
fn a_missing_required_argument_prints_the_sub_verbs_lines() {
    // A named KB: without one, a machine with a ~/kb says first that it
    // answers from there (#1676).
    let (stdout, stderr, code) = run("gate cover --kb .");
    assert_eq!((stdout.as_str(), code), ("", 1));
    assert!(
        stderr.starts_with("writfold kb: usage: gate run"),
        "{stderr}"
    );
    assert!(
        stderr.contains("\nnext: writfold kb gate as its usage says"),
        "{stderr}"
    );
    assert!(
        stderr.contains("\n  gate cover <id> --from FILE|- --by WHO"),
        "{stderr}"
    );
    assert!(!stderr.contains("(see: writfold kb help"), "{stderr}");
}

#[test]
fn an_unknown_flag_prints_the_verbs_lines_after_claps_message() {
    let (stdout, stderr, code) = run("find --bogus");
    assert_eq!((stdout.as_str(), code), ("", 1));
    let message = stderr.find("unexpected argument '--bogus'");
    let next = stderr.find("next: writfold kb find as its usage says");
    assert!(message.is_some() && next > message, "{stderr}");
    assert!(stderr.contains("\n  find --where EXPR"), "{stderr}");
}

#[test]
fn an_unknown_verb_keeps_the_pointer_and_the_nearest_name() {
    let (stdout, stderr, code) = run("fnd x");
    assert_eq!((stdout.as_str(), code), ("", 1));
    assert!(stderr.contains("'find'"), "{stderr}");
    assert!(
        stderr.ends_with("(see: writfold kb help, or writfold kb <verb> --help)\n"),
        "{stderr}"
    );
    assert!(!stderr.contains("next:"), "{stderr}");
}

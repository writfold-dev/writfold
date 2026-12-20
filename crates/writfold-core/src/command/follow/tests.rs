//! Reading through what a command runs (#714): one row for each form.
use crate::command::{Dir, read_invocations};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// Each member read from `line`, as `words`, `!` before one whose rest was
/// not all read and `?` before one holding an unread substitution.
fn members(line: &str) -> Vec<String> {
    read_invocations(line, "/w/a", Some("/home/u"))
        .into_iter()
        .map(|(inv, _)| {
            let mark = match (inv.partial, inv.unread) {
                (true, _) => "!",
                (_, true) => "?",
                _ => "",
            };
            alloc::format!("{mark}{}", inv.words.join(" "))
        })
        .collect()
}

/// The cases whose members are not the ones wanted, each as a line.
fn wrong(cases: &[(&str, &[&str])]) -> Vec<String> {
    let mut out = Vec::new();
    for (line, want) in cases {
        let want: Vec<String> = want.iter().map(ToString::to_string).collect();
        let found = members(line);
        if found != want {
            out.push(alloc::format!("{line}: wanted {want:?}, read {found:?}"));
        }
    }
    out
}

#[test]
fn a_shells_literal_dash_c_and_eval_are_read_as_command_lists() {
    assert_eq!(
        wrong(&[
            (
                "bash -c 'git push origin main'",
                &["bash -c", "git push origin main"]
            ),
            (
                "sh -c \"cd api && git commit -m x\"",
                &["sh -c", "cd api", "git commit -m x"],
            ),
            ("bash -lc 'git push'", &["bash -lc git push"]),
            ("bash -l -c 'git push' arg0", &["bash -l -c", "git push"]),
            ("eval git push origin main", &["git push origin main"]),
            ("eval 'git status; git push'", &["git status", "git push"]),
            (
                "bash -c 'bash -c \"git push\"'",
                &["bash -c", "bash -c", "git push"]
            ),
        ]),
        Vec::<String>::new()
    );
}

#[test]
fn a_member_read_through_a_shell_acts_in_the_directory_it_was_run_from() {
    let read = read_invocations("cd /w/b && sh -c 'git push'", "/w/a", None);
    let dirs: Vec<Dir> = read.into_iter().map(|(i, _)| i.dir).collect();
    assert_eq!(dirs[1], Dir::At("/w/b".to_string()));
}

#[test]
fn a_word_with_an_expansion_where_a_script_is_read_stays_left() {
    assert_eq!(
        wrong(&[
            ("bash -c \"$CMD\"", &["bash -c $CMD"]),
            ("eval \"$X\"", &["eval $X"]),
            ("eval git $VERB", &["eval git $VERB"]),
            ("xargs", &["xargs"]),
        ]),
        Vec::<String>::new()
    );
}

#[test]
fn nesting_is_read_to_a_depth_of_four_and_no_deeper() {
    let four = "sh -c 'sh -c \"sh -c \\\"sh -c \\\\\\\"git push\\\\\\\"\\\"\\\"'";
    assert_eq!(
        members(four),
        ["sh -c", "sh -c", "sh -c", "sh -c", "git push"]
    );
    let deep = "sh -c 'sh -c \"sh -c \\\"sh -c \\\\\\\"sh -c x\\\\\\\"\\\"\\\"'";
    let found = members(deep);
    assert_eq!(
        found,
        ["sh -c", "sh -c", "sh -c", "sh -c", "sh -c x"],
        "past four levels the shell is left as it was"
    );
}

#[test]
fn literal_substitutions_are_read_and_a_commit_message_is_cat() {
    assert_eq!(
        wrong(&[
            ("echo \"$(git push)\"", &["git push", "echo $(git push)"]),
            ("echo \"`git push`\"", &["git push", "echo `git push`"]),
            ("echo `git push`", &["?echo `git push`"]),
            (
                "git commit -m \"$(cat <<'EOF'\nfix (a) and :)\n\nbody\nEOF\n)\"",
                &[
                    "cat",
                    "git commit -m $(cat <<'EOF'\nfix (a) and :)\n\nbody\nEOF\n)",
                ],
            ),
            ("echo \"$((1+2))\"", &["echo $((1+2))"]),
        ]),
        Vec::<String>::new()
    );
}

#[test]
fn a_substitution_that_does_not_end_is_marked_unread() {
    assert_eq!(
        wrong(&[("echo \"$(git push\"", &["?echo $(git push"])]),
        Vec::<String>::new()
    );
}

#[test]
fn the_inner_command_of_a_runner_is_read_and_its_rest_marked() {
    assert_eq!(
        wrong(&[
            (
                "git ls-files | xargs git add",
                &["git ls-files", "!git add"],
            ),
            ("xargs -n 1 -I{} gh gist create {}", &["!gh gist create {}"]),
            (
                "find . -name '*.md' -exec gh gist create {} \\;",
                &["find . -name *.md -exec", "!gh gist create {}"],
            ),
            (
                "find . -execdir git add {} +",
                &["find . -execdir", "!git add {}"]
            ),
            ("watch -n 5 git status", &["!git status"]),
            ("timeout 10 git push", &["!git push"]),
            ("timeout -s KILL 10 git push", &["!git push"]),
            ("nice -n 5 git push", &["!git push"]),
            ("xargs sh -c 'git push'", &["!sh -c", "!git push"]),
        ]),
        Vec::<String>::new()
    );
}

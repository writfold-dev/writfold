//! A rule on a `writfold kb` command meets every spelling of it the program
//! takes, and the lines nothing can tell.
use writfold_kb::guard::rules::{Rule, parse};
use writfold_kb::shell::read_invocations;

const RULES: [(&str, &str); 2] = [
    (
        "no-self-waiver",
        include_str!("../../../fixtures/kb/strict/.writfold/guards/no-self-waiver.toml"),
    ),
    (
        "no-self-not-applicable",
        include_str!("../../../fixtures/kb/strict/.writfold/guards/no-self-not-applicable.toml"),
    ),
];

fn rules() -> Vec<Rule> {
    writfold_app::kb::judge_own_lines();
    RULES
        .iter()
        .filter_map(|(id, text)| parse(text, id, id).ok())
        .collect()
}

fn named(rule: &Rule, line: &str) -> bool {
    read_invocations(line, "/", None)
        .iter()
        .any(|(inv, _)| rule.names(inv))
}

/// Every way of writing `writfold kb FAMILY ACTION` that runs it, or that
/// nothing can tell apart from running it.
fn spellings(family: &str, action: &str) -> Vec<String> {
    let tail = format!("{family} {action} unit");
    let mid = |option: &str| format!("writfold kb {family} {option} {action} unit");
    let mut all = vec![
        format!("writfold kb {tail}"),
        mid("--json"),
        mid("--reason d"),
        mid("--reason=d"),
        mid("--by me"),
        mid("--kb /k"),
        mid("--budget-tokens 5"),
        mid("--color never --run r"),
        mid("--"),
        format!("writfold kb {family} \"{action}\" unit"),
        format!("writfold kb {family} '{action}' unit"),
        format!("writfold kb \\{family} {action} unit"),
        format!("/usr/local/bin/writfold kb {family} --json {action} unit"),
        format!("writfold.exe kb {family} --json {action} unit"),
        format!("X=1 env writfold kb {family} --json {action}"),
        format!("sudo writfold kb {family} --json {action}"),
        format!("command writfold kb {family} --json {action}"),
        format!("echo ok && writfold kb {family} --json {action}"),
        format!("bash -c 'writfold kb {family} --json {action} unit'"),
        format!("echo $(writfold kb {family} --json {action} unit)"),
        format!("timeout 5 writfold kb {family} --json {action} unit"),
    ];
    // Lines the program refuses or that nothing can read.
    all.extend([
        format!("writfold kb --json {tail}"),
        format!("writfold kb {family} --no-such-flag {action}"),
        format!("writfold kb {family} $ACTION unit"),
        format!("writfold kb $FAMILY {action} unit"),
        format!("writfold $KB {tail}"),
        format!("echo unit | xargs writfold kb {family}"),
        format!("echo {family} {action} | xargs writfold kb"),
        format!("$W kb {tail}"),
    ]);
    all
}

#[test]
fn every_rule_of_the_strict_example_meets_every_spelling() {
    let rules = rules();
    assert_eq!(rules.len(), RULES.len());
    let mut missed = Vec::new();
    for rule in &rules {
        for command in &rule.commands {
            let [_, _, family, action] = command.as_slice() else {
                missed.push(format!("{}: {command:?} is not family and action", rule.id));
                continue;
            };
            missed.extend(
                spellings(family, action)
                    .into_iter()
                    .filter(|line| !named(rule, line))
                    .map(|line| format!("{}: {line}", rule.id)),
            );
        }
    }
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}

#[test]
fn another_verb_and_help_are_not_named() {
    for rule in rules() {
        for line in [
            "writfold kb gate status",
            "writfold kb gate --json status",
            "writfold kb gate run unit --run waive",
            "writfold kb plan status",
            "writfold kb find waive",
            "writfold kb gate waive --help",
            "writfold kb gate --help waive",
            "writfold kb help gate",
            "writfold kb flow show",
            "writfold kb guard record",
            "writfold-other kb gate waive",
            "echo writfold kb gate waive",
        ] {
            assert!(!named(&rule, line), "{}: {line}", rule.id);
        }
    }
}

/// Git's global options are dropped before a rule compares, as they were.
#[test]
fn git_is_read_as_before() {
    let text = "schema = \"writfold-guard-rule/1\"\nid = \"g\"\nevent = \"pre-tool-use\"\ncommands = [\"git commit\"]\nrequire = [\"never\"]\naction = \"ask\"\ndescription = \"d\"\n";
    let rule = parse(text, "g", "g");
    assert!(rule.as_ref().is_ok_and(|rule| {
        ["git -C x commit", "/usr/bin/git -c a=b commit -m m"]
            .iter()
            .all(|line| named(rule, line))
    }));
}

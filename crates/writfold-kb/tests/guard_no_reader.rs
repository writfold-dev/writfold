//! A host that gave the guards no parser for `writfold kb` lines is asked,
//! never answered as if the line were read.
use writfold_kb::guard::rules::parse;
use writfold_kb::shell::read_invocations;

#[test]
fn with_no_parser_a_line_of_ours_cannot_be_told() {
    let text = "schema = \"writfold-guard-rule/1\"\nid = \"w\"\nevent = \"pre-tool-use\"\ncommands = [\"writfold kb gate waive\"]\nrequire = [\"never\"]\naction = \"ask\"\ndescription = \"d\"\n";
    let rule = parse(text, "w", "w");
    assert!(rule.is_ok());
    let named = |line: &str| {
        rule.as_ref().is_ok_and(|rule| {
            (read_invocations(line, "/", None).iter()).any(|(inv, _)| rule.names(inv))
        })
    };
    for line in [
        "writfold kb gate waive u",
        "writfold kb gate --json waive u",
        "writfold kb gate --reason r waive u",
    ] {
        assert!(named(line), "{line}");
    }
    assert!(!named("writfold kb find text"));
    assert!(!named("git commit -m waive"));
}

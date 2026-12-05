//! What a policy leaves open (#394): one case per `[[default]]` row of
//! `laws/laws.toml`, from the strict example (`fixtures/kb/strict`, which
//! leaves nothing open): the row is listed `left-open` when its key is
//! absent and under an open value, `soaking` under a soak value, and gone
//! under a value that closes it. A file that does not parse makes
//! `left_open` unknown, never 0.
mod support;

use serde_json::Value;
use std::path::Path;
use support::{TestResult, World, world};
use writfold_kb::Verb;

const STRICT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/kb/strict/.writfold"
);
const MODE: &str =
    "schema = \"writfold-delivery-mode/1\"\nmode = \"note\"\nchecks = [\"claims.cited-fresh\"]\n";
const REQUIRED: &str = "schema = \"writfold-plan-required/1\"\nstart = [\"ship\"]\n";
const SHIP: &str = "schema = \"writfold-plan-template/1\"\nname = \"ship\"\nsteps = [\"ship\"]\n";

/// One change to the strict example's files.
enum Edit {
    Put(&'static str, &'static str),
    Replace(&'static str, &'static str, &'static str),
    Remove(&'static str),
}

fn copy(from: &Path, to: &Path) -> TestResult {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let path = entry?.path();
        let target = to.join(path.file_name().ok_or("name")?);
        match path.is_dir() {
            true => copy(&path, &target)?,
            false => {
                std::fs::copy(&path, &target)?;
            }
        }
    }
    Ok(())
}

fn strict(edits: &[Edit]) -> TestResult<World> {
    let w = world(&[])?;
    let dir = w.kb.join(".writfold");
    copy(Path::new(STRICT), &dir)?;
    for edit in edits {
        match edit {
            Edit::Put(file, text) => {
                let path = dir.join(file);
                std::fs::create_dir_all(path.parent().ok_or("parent")?)?;
                std::fs::write(path, text)?;
            }
            Edit::Replace(file, from, to) => {
                let text = std::fs::read_to_string(dir.join(file))?;
                assert!(text.contains(from), "{file} has no {from:?}");
                std::fs::write(dir.join(file), text.replacen(from, to, 1))?;
            }
            Edit::Remove(file) => std::fs::remove_file(dir.join(file))?,
        }
    }
    Ok(w)
}

fn policy(w: &World) -> TestResult<Value> {
    let mut request = w.request(Verb::Policy);
    request.json = true;
    Ok(serde_json::from_str(&writfold_kb::run(&request)?.text)?)
}

/// How the row for `key` stands: `left-open`, `soaking` or `gone`.
fn stands(answer: &Value, key: &str) -> TestResult<String> {
    let rows = answer["rows"].as_array().ok_or("rows")?;
    let found: Vec<&str> = (rows.iter())
        .filter(|r| r["id"] == key && (r["kind"] == "left-open" || r["kind"] == "soaking"))
        .filter_map(|r| r["kind"].as_str())
        .collect();
    Ok(match found.as_slice() {
        [] => "gone".into(),
        [one] => (*one).into(),
        _ => format!("{found:?}"),
    })
}

#[test]
fn the_strict_example_leaves_nothing_open() -> TestResult {
    let answer = policy(&strict(&[])?)?;
    assert_eq!(answer["trailer"]["left_open"], 0, "{answer}");
    assert_eq!(answer["trailer"]["soaking"], 3, "{answer}");
    for key in ["unclassified", "kb.published", "mode"] {
        assert_eq!(stands(&answer, key)?, "soaking", "{key}");
    }
    Ok(())
}

#[test]
fn each_default_row_is_listed_open_soaking_or_gone() -> TestResult {
    use Edit::*;
    const GUARD: &str = "deliveries/guard.toml";
    const GATE: &str = "gates/review.toml";
    let cases: Vec<(&str, Vec<Edit>, &str)> = vec![
        (
            "unclassified",
            vec![Replace(GUARD, "unclassified = \"log\"", "")],
            "left-open",
        ),
        (
            "unclassified",
            vec![Replace(GUARD, "= \"log\"", "= \"pass\"")],
            "left-open",
        ),
        (
            "unclassified",
            vec![Replace(GUARD, "= \"log\"", "= \"ask\"")],
            "gone",
        ),
        ("posture", vec![Remove("guards.toml")], "left-open"),
        (
            "posture",
            vec![Replace(
                "guards.toml",
                "posture = \"ask\"",
                "posture = \"open\"",
            )],
            "left-open",
        ),
        ("posture", vec![], "gone"),
        (
            "takes",
            vec![Replace(GATE, "takes = ", "# takes = ")],
            "left-open",
        ),
        (
            "takes",
            vec![Replace(
                GATE,
                "\"citation\"]",
                "\"citation\", \"statement\"]",
            )],
            "left-open",
        ),
        ("takes", vec![], "gone"),
        (
            "evidence",
            vec![Replace(GATE, "evidence = \"own\"", "")],
            "left-open",
        ),
        ("evidence", vec![], "gone"),
        (
            "not_applicable",
            vec![Replace(GATE, "not_applicable = []", "")],
            "left-open",
        ),
        ("not_applicable", vec![], "gone"),
        (
            "accept",
            vec![Replace(GATE, "accept = [\"attested\"]", "")],
            "left-open",
        ),
        (
            "accept",
            vec![Replace(
                GATE,
                "[\"attested\"]",
                "[\"attested\", \"waived\"]",
            )],
            "left-open",
        ),
        ("accept", vec![], "gone"),
        (
            "waivable",
            vec![Put("deliveries/note.toml", MODE)],
            "left-open",
        ),
        (
            "waivable",
            vec![Put(
                "deliveries/note.toml",
                concat!(
                    "schema = \"writfold-delivery-mode/1\"\nmode = \"note\"\nchecks = [\"claims.cited-fresh\"]\n",
                    "waivable = []\n"
                ),
            )],
            "gone",
        ),
        (
            "min_citations",
            vec![Put("deliveries/note.toml", MODE)],
            "left-open",
        ),
        (
            "min_citations",
            vec![Put(
                "deliveries/note.toml",
                concat!(
                    "schema = \"writfold-delivery-mode/1\"\nmode = \"note\"\nchecks = [\"claims.cited-fresh\"]\n",
                    "min_citations = 1\n"
                ),
            )],
            "gone",
        ),
        (
            "unskippable",
            vec![
                Put("plans/ship.toml", SHIP),
                Put("plans/required.toml", REQUIRED),
            ],
            "left-open",
        ),
        (
            "unskippable",
            vec![
                Put("plans/ship.toml", SHIP),
                Put(
                    "plans/required.toml",
                    concat!(
                        "schema = \"writfold-plan-required/1\"\nstart = [\"ship\"]\n",
                        "unskippable = [\"ship\"]\n"
                    ),
                ),
            ],
            "gone",
        ),
        ("close_requires", vec![Remove("runs.toml")], "left-open"),
        (
            "close_requires",
            vec![Replace("runs.toml", "[\"gates.met\"]", "[]")],
            "left-open",
        ),
        ("close_requires", vec![], "gone"),
        (
            "kb.published",
            vec![Remove("guards/publish-before-stop.toml")],
            "left-open",
        ),
        ("kb.published", vec![], "soaking"),
        (
            "kb.published",
            vec![Put(
                "guards/publish-before-stop.toml",
                "schema = \"writfold-guard-rule/1\"\nid = \"publish-before-stop\"\nevent = \"stop\"\nrequire = [\"kb.published\"]\naction = \"block\"\nlimit = 2\n",
            )],
            "gone",
        ),
        ("mode", vec![], "soaking"),
        (
            "mode",
            vec![Replace(
                "guards/commit-needs-gates.toml",
                "\nmode = \"audit\"",
                "",
            )],
            "gone",
        ),
    ];
    let keys: Vec<&str> = cases.iter().map(|(k, _, _)| *k).collect();
    let register =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../laws/laws.toml"))?;
    for line in register.lines().filter_map(|l| l.strip_prefix("key = \"")) {
        let key = line.trim_end_matches('"');
        assert!(keys.contains(&key), "no case for the [[default]] row {key}");
    }
    for (key, edits, want) in &cases {
        let answer = policy(&strict(edits)?)?;
        assert_eq!(stands(&answer, key)?, *want, "{key}: {answer}");
        let open = answer["trailer"]["left_open"].as_u64().ok_or("left_open")?;
        // A mode file opens both of its keys until each is written.
        let alone = !matches!(*key, "waivable" | "min_citations");
        if *want == "left-open" || alone {
            assert_eq!(open > 0, *want == "left-open", "{key}: {answer}");
        }
    }
    Ok(())
}

#[test]
fn a_policy_file_that_does_not_parse_leaves_left_open_unknown() -> TestResult {
    let w = strict(&[Edit::Put(
        "runs.toml",
        "schema = \"writfold-run-policy/1\"\nclose_requires = [\"bogus\"\n",
    )])?;
    let answer = policy(&w)?;
    assert_eq!(answer["trailer"]["left_open"], "unknown", "{answer}");
    let mut request = w.request(Verb::Policy);
    request.now = Some(support::NOW);
    let (text, _) = w.run(&request)?;
    assert!(text.contains("left_open=unknown"), "{text}");
    Ok(())
}

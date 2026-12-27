//! Corpus, pattern-table, and machine-secret filtering tests for #1824.
use super::{TestResult, walk_files};
use std::path::Path;
use writfold_kb::write::commit::secret::{PATTERNS, check_text, machine_secrets_from};

const PLANTED_PARTS: [(&str, &str); 24] = [
    ("sk-proj-", "Ab12Cd34Ef56Gh78Ij90KlMnOp"),
    ("sk-ant-", "api03-Ab12Cd34Ef56Gh78Ij90Kl"),
    ("sk-svcacct-", "Ab12Cd34Ef56Gh78Ij90KlMn"),
    ("sk-", "Ab12Cd34Ef56Gh78Ij90KlMn"),
    ("sk_live_", "Ab12Cd34Ef56Gh78Ij90KlMnOp"),
    ("rk_live_", "Ab12Cd34Ef56Gh78Ij90KlMnOp"),
    ("ghp_", "Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx"),
    ("gho_", "Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx"),
    ("ghs_", "Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx"),
    ("ghr_", "Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx"),
    ("ghu_", "Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx"),
    ("github_pat_", "11ABCDEFG0123456789_AbCdEfGhIjKlMnOpQrSt"),
    ("glpat-", "Ab12Cd34Ef56Gh78Ij90Kl"),
    ("npm_", "Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx"),
    ("hf_", "Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx"),
    ("AIza", "SyAb12Cd34Ef56Gh78Ij90KlMnOpQrStUvW"),
    ("xoxb-", "123456789012-123456789012-AbCdEf"),
    ("xoxp-", "123456789012-123456789012-AbCdEf"),
    ("xoxa-", "123456789012-123456789012-AbCdEf"),
    ("xoxr-", "123456789012-123456789012-AbCdEf"),
    ("xapp-", "1-A0123456789-1234567890123-AbCdEf"),
    ("pypi-", "AgEIcHlwaS5vcmcCJD1234567890AbCdEf"),
    ("AKIA", "IOSFODNN7EXAMPLE"),
    ("ASIA", "IOSFODNN7EXAMPLE"),
];

fn planted_examples() -> [(&'static str, String); 24] {
    PLANTED_PARTS.map(|(prefix, tail)| (prefix, format!("{prefix}{tail}")))
}

#[test]
fn honest_writes_repo_docs_and_fixtures_pass() -> TestResult {
    let honest = include_str!("../honest_writes.txt");
    assert_eq!(check_text("honest_writes.txt", honest, &[]), None);

    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .ok_or("missing repo root")?;
    let mut files = Vec::new();
    walk_files(&repo_root.join("docs"), &mut files)?;
    walk_files(&repo_root.join("fixtures/kb"), &mut files)?;
    assert!(!files.is_empty());

    let mut hits = Vec::new();
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else {
            continue;
        };
        let rel = file
            .strip_prefix(repo_root)
            .unwrap_or(&file)
            .display()
            .to_string();
        if let Some(hit) = check_text(&rel, &text, &[]) {
            hits.push(hit);
        }
    }
    assert!(
        hits.is_empty(),
        "unexpected secret hits in repo docs/fixtures: {hits:#?}"
    );
    Ok(())
}

#[test]
fn every_pattern_in_table_is_refused_by_a_planted_example() -> TestResult {
    let examples = planted_examples();
    assert_eq!(examples.len(), PATTERNS.len());
    for ((prefix, sample), pat) in examples.iter().zip(PATTERNS.iter()) {
        assert_eq!(*prefix, pat.prefix);
        let text = format!("line one\nline two\nvalue = {sample}\n");
        let hit = check_text("runs/r/checkpoint.md", &text, &[])
            .ok_or_else(|| format!("expected refusal for prefix {prefix} ({sample})"))?;
        assert_eq!(hit.line, 3, "wrong line for {prefix}");
        assert_eq!(hit.kind, pat.kind, "wrong kind for {prefix}");
    }
    Ok(())
}

#[test]
fn machine_secret_filtering_excludes_git_identity_numbers_paths_and_short() {
    let vars = [
        ("GIT_AUTHOR_NAME", "Tarek Nawara Long Author Name"),
        ("GIT_COMMITTER_EMAIL", "tarek.nawara@example.com"),
        ("MAX_TOKENS", "10000000000000000000"),
        ("MY_API_KEY", "short123"),
        ("NUMERIC_TOKEN", "12345678901234567890"),
        ("PATH_SECRET", "/home/tarek/some/very/long/path"),
        ("SERVICE_API_KEY", "real-machine-secret-9876543210"),
        ("APP_PASSWORD", "another-machine-password-12345"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()));
    let auth = r#"{
        "token_type": "BearerLongEnoughToTest",
        "access_token": "auth-json-access-token-value-12345",
        "short_token": "tiny"
    }"#;
    let found = machine_secrets_from(vars, Some(auth));
    assert!(found.contains(&"real-machine-secret-9876543210".to_owned()));
    assert!(found.contains(&"another-machine-password-12345".to_owned()));
    assert!(found.contains(&"auth-json-access-token-value-12345".to_owned()));
    assert!(!found.iter().any(|v| v.contains("Tarek")));
    assert!(!found.iter().any(|v| v.contains("100000")));
    assert!(!found.iter().any(|v| v.contains("short123")));
    assert!(!found.iter().any(|v| v.contains("12345678901234567890")));
    assert!(!found.iter().any(|v| v.starts_with('/')));
    assert!(!found.iter().any(|v| v.contains("BearerLongEnough")));
}

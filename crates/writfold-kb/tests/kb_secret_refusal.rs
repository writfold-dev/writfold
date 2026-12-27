//! Pre-commit strict secret refusal (#1824).
use std::path::{Path, PathBuf};
use writfold_kb::gate::contain::Contain;
use writfold_kb::workspace::SecretBypass;
use writfold_kb::write::Write;
use writfold_kb::write::commit::secret::{PATTERNS, check_text, machine_secrets_from};
use writfold_kb::write::record::{Decision, Ticket};
use writfold_kb::write::run::{Checkpoint, NewRun};
use writfold_kb::{Request, Verb};
use writfold_runtime::testdir::Dir;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const NOW: i64 = 1_777_000_000;

fn git(dir: &Path, args: &[&str]) -> TestResult<String> {
    let out = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Tarek Nawara")
        .env("GIT_AUTHOR_EMAIL", "tarek@example.com")
        .env("GIT_COMMITTER_NAME", "Tarek Nawara")
        .env("GIT_COMMITTER_EMAIL", "tarek@example.com")
        .output()?;
    if !out.status.success() {
        return Err(format!(
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        )
        .into());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn make_kb(name: &str, commit_mode: &str) -> TestResult<(Dir, PathBuf)> {
    let dir = Dir::new(name)?;
    let kb = dir.path().to_path_buf();
    git(&kb, &["init", "-q", "-b", "main"])?;
    git(&kb, &["config", "user.name", "Tarek Nawara"])?;
    git(&kb, &["config", "user.email", "tarek@example.com"])?;
    let init = Request {
        verb: Verb::Init(writfold_kb::init::Init {
            dir: None,
            example: None,
            dry_run: false,
        }),
        kb: None,
        cwd: kb.clone(),
        budget: 1000,
        cursor: None,
        json: false,
        now: Some(NOW),
        probe: writfold_kb::write::no_probe,
        contain: Contain::default(),
    };
    writfold_kb::run(&init)?;
    if commit_mode == "none" {
        std::fs::write(
            kb.join(".writfold/kb.toml"),
            "schema = \"writfold-kb/1\"\ncommit = \"none\"\n",
        )?;
        git(&kb, &["add", ".writfold/kb.toml"])?;
        git(&kb, &["commit", "-q", "-m", "commit none"])?;
    }
    Ok((dir, kb))
}

fn req(kb: &Path, verb: Verb, bypass: SecretBypass) -> Request {
    Request {
        verb,
        kb: Some(kb.to_path_buf()),
        cwd: kb.to_path_buf(),
        budget: 1000,
        cursor: None,
        json: false,
        now: Some(NOW + 60),
        probe: writfold_kb::write::no_probe,
        contain: Contain {
            allow_secret_shape: bypass,
            ..Contain::default()
        },
    }
}

fn walk_files(dir: &Path, out: &mut Vec<PathBuf>) -> TestResult {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            walk_files(&path, out)?;
        } else if path.is_file() {
            out.push(path);
        }
    }
    Ok(())
}

#[test]
fn honest_writes_repo_docs_and_fixtures_pass() -> TestResult {
    let honest = include_str!("honest_writes.txt");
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
    let examples: [(&str, String); 24] = [
        (
            "sk-proj-",
            format!("{}Ab12Cd34Ef56Gh78Ij90KlMnOp", "sk-proj-"),
        ),
        (
            "sk-ant-",
            format!("{}api03-Ab12Cd34Ef56Gh78Ij90Kl", "sk-ant-"),
        ),
        (
            "sk-svcacct-",
            format!("{}Ab12Cd34Ef56Gh78Ij90KlMn", "sk-svcacct-"),
        ),
        ("sk-", format!("{}Ab12Cd34Ef56Gh78Ij90KlMn", "sk-")),
        (
            "sk_live_",
            format!("{}Ab12Cd34Ef56Gh78Ij90KlMnOp", "sk_live_"),
        ),
        (
            "rk_live_",
            format!("{}Ab12Cd34Ef56Gh78Ij90KlMnOp", "rk_live_"),
        ),
        (
            "ghp_",
            format!("{}Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx", "ghp_"),
        ),
        (
            "gho_",
            format!("{}Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx", "gho_"),
        ),
        (
            "ghs_",
            format!("{}Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx", "ghs_"),
        ),
        (
            "ghr_",
            format!("{}Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx", "ghr_"),
        ),
        (
            "ghu_",
            format!("{}Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx", "ghu_"),
        ),
        (
            "github_pat_",
            format!("{}11ABCDEFG0123456789_AbCdEfGhIjKlMnOpQrSt", "github_pat_"),
        ),
        ("glpat-", format!("{}Ab12Cd34Ef56Gh78Ij90Kl", "glpat-")),
        (
            "npm_",
            format!("{}Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx", "npm_"),
        ),
        (
            "hf_",
            format!("{}Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx", "hf_"),
        ),
        (
            "AIza",
            format!("{}SyAb12Cd34Ef56Gh78Ij90KlMnOpQrStUvW", "AIza"),
        ),
        (
            "xoxb-",
            format!("{}123456789012-123456789012-AbCdEf", "xoxb-"),
        ),
        (
            "xoxp-",
            format!("{}123456789012-123456789012-AbCdEf", "xoxp-"),
        ),
        (
            "xoxa-",
            format!("{}123456789012-123456789012-AbCdEf", "xoxa-"),
        ),
        (
            "xoxr-",
            format!("{}123456789012-123456789012-AbCdEf", "xoxr-"),
        ),
        (
            "xapp-",
            format!("{}1-A0123456789-1234567890123-AbCdEf", "xapp-"),
        ),
        (
            "pypi-",
            format!("{}AgEIcHlwaS5vcmcCJD1234567890AbCdEf", "pypi-"),
        ),
        ("AKIA", format!("{}IOSFODNN7EXAMPLE", "AKIA")),
        ("ASIA", format!("{}IOSFODNN7EXAMPLE", "ASIA")),
    ];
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

fn new_run_checkpoint(task: &str, note: &str) -> Verb {
    Verb::Write(Write::Checkpoint(Checkpoint {
        run: None,
        new_run: Some(NewRun {
            project: "demo".into(),
            task: task.into(),
            mode: None,
            key: None,
        }),
        note: note.into(),
        artifacts: Vec::new(),
    }))
}

#[test]
fn every_record_writer_on_committing_kb_passes_with_no_hit() -> TestResult {
    let (_dir, kb) = make_kb("secret-writers", "each-write")?;
    let cp_new = writfold_kb::run(&req(
        &kb,
        new_run_checkpoint(
            "exercise writers",
            "sk-survival guide and sha256 digests pass",
        ),
        SecretBypass::None,
    ))?;
    assert_eq!(cp_new.exit, 0);

    let ticket = writfold_kb::run(&req(
        &kb,
        Verb::Write(Write::Ticket(Ticket {
            ticket: "SK-42".into(),
            title: "sk-survival ticket".into(),
            status: Some("todo".into()),
            summary: Some("session token_type Bearer".into()),
            ..Ticket::default()
        })),
        SecretBypass::None,
    ))?;
    assert_eq!(ticket.exit, 0);

    let dec = writfold_kb::run(&req(
        &kb,
        Verb::Write(Write::Decision(Decision {
            title: "Use strict token table".into(),
            target_source: "demo/sk-42.md".into(),
            why: Some("avoid tripping on MAX_TOKENS=100000".into()),
            references: vec!["SK-42".into()],
            project: Some("demo".into()),
            ..Decision::default()
        })),
        SecretBypass::None,
    ))?;
    assert_eq!(dec.exit, 0);

    let status = git(&kb, &["status", "--porcelain"])?;
    assert!(status.trim().is_empty(), "expected clean tree: {status}");
    Ok(())
}

#[test]
fn secret_in_write_refused_exit_2_no_file_no_note_no_commit() -> TestResult {
    let (_dir, kb) = make_kb("secret-refuse", "each-write")?;
    let head_before = git(&kb, &["rev-parse", "HEAD"])?;
    let pem = concat!(
        "found key:\n",
        "-----BEGIN ",
        "PRIVATE KEY-----\n",
        "MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIB\n",
        "-----END ",
        "PRIVATE KEY-----"
    );
    let err = writfold_kb::run(&req(
        &kb,
        new_run_checkpoint("bad write", pem),
        SecretBypass::None,
    ))
    .err()
    .ok_or("expected secret refusal")?;

    assert_eq!(err.exit_code(), 2, "expected exit 2, got: {err}");
    let msg = err.to_string();
    assert!(msg.contains("looks like a private key"), "{msg}");
    assert!(msg.contains("nothing was written"), "{msg}");
    assert!(!msg.contains("MIIEvQIBADAN"), "leaked secret: {msg}");

    assert_eq!(git(&kb, &["rev-parse", "HEAD"])?, head_before);
    assert!(git(&kb, &["status", "--porcelain"])?.trim().is_empty());
    let notes_dir = kb.join(".git/writfold/commit-notes");
    if notes_dir.exists() {
        assert_eq!(std::fs::read_dir(&notes_dir)?.count(), 0);
    }
    Ok(())
}

#[test]
fn allow_secret_shape_holds_for_operator_only() -> TestResult {
    let (_dir, kb) = make_kb("secret-bypass", "each-write")?;
    let token = format!("{}Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx", "ghp_");

    // Model and Unwitnessed set nothing aside.
    for bypass in [SecretBypass::Model, SecretBypass::Unwitnessed] {
        let head_before = git(&kb, &["rev-parse", "HEAD"])?;
        let err = writfold_kb::run(&req(
            &kb,
            new_run_checkpoint("bypass test", &format!("token {token}")),
            bypass,
        ))
        .err()
        .ok_or("expected refusal for non-operator bypass")?;
        assert_eq!(err.exit_code(), 2);
        assert!(err.to_string().contains("sets nothing aside"), "{err}");
        assert_eq!(git(&kb, &["rev-parse", "HEAD"])?, head_before);
    }

    // OperatorTyped and OperatorAnswer let the write through.
    for (idx, bypass) in [SecretBypass::OperatorTyped, SecretBypass::OperatorAnswer]
        .into_iter()
        .enumerate()
    {
        let head_before = git(&kb, &["rev-parse", "HEAD"])?;
        let out = writfold_kb::run(&req(
            &kb,
            Verb::Write(Write::Ticket(Ticket {
                ticket: format!("DEMO-{}", idx + 1),
                title: "allowed token shape".into(),
                status: Some("todo".into()),
                summary: Some(format!("literal {token}")),
                ..Ticket::default()
            })),
            bypass,
        ))?;
        assert_eq!(out.exit, 0);
        assert_ne!(git(&kb, &["rev-parse", "HEAD"])?, head_before);
    }
    Ok(())
}

#[test]
fn hook_refuses_secret_in_committing_kb() -> TestResult {
    let (_dir, kb) = make_kb("secret-hook", "each-write")?;
    let token = format!("{}Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx", "ghp_");
    let payload = serde_json::json!({
        "session_id": "sess-secret-1",
        "cwd": kb.display().to_string(),
        "last_assistant_message": format!("token {token}")
    })
    .to_string();
    let env = writfold_kb::hook::HookEnv {
        kb: Some(kb.clone()),
        cwd: kb.clone(),
        now: Some(NOW + 120),
        home: None,
    };
    let out = writfold_kb::hook::run("stop", &payload, &env);
    assert!(
        out.stderr.contains("looks like a GitHub token"),
        "expected refusal on stderr, got: {}",
        out.stderr
    );
    assert!(
        !out.stderr.contains("ghp_Ab12Cd34"),
        "hook leaked secret: {}",
        out.stderr
    );
    let draft = kb.join(".git/writfold/drafts/sess-secret-1.json");
    assert!(!draft.exists(), "draft file must not be written on refusal");
    Ok(())
}

#[test]
fn commit_none_leaves_behaviour_unchanged() -> TestResult {
    let (_dir, kb) = make_kb("secret-none", "none")?;
    let token = format!("{}Ab12Cd34Ef56Gh78Ij90KlMnOpQrStUvWx", "ghp_");
    let out = writfold_kb::run(&req(
        &kb,
        new_run_checkpoint("no commit", &format!("token {token}")),
        SecretBypass::None,
    ))?;
    assert_eq!(out.exit, 0);
    Ok(())
}

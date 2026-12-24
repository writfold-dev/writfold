use super::*;
use writfold_harness_view::usage::asked::Asked;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// A fake `codex` on a `PATH` of its own, and a work tree beside it.
struct Fake {
    dir: writfold_runtime::testdir::Dir,
}

const SESSION: &str = "s-20261223-secret";
const LONG: Duration = Duration::from_secs(20);

impl Fake {
    fn new(name: &str) -> TestResult<Self> {
        let dir = writfold_runtime::testdir::Dir::new(name)?;
        for part in ["bin", "work tree", "state"] {
            fs::create_dir(dir.path().join(part))?;
        }
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/usage/fixtures/codex.sh");
        std::os::unix::fs::symlink(script, dir.path().join("bin/codex"))?;
        let fake = Fake { dir };
        fake.says(
            1,
            r#"{"id":1,"result":{"userAgent":"writfold/0.174.0 (test)"}}"#,
        )?;
        fake.says(
            2,
            r#"{"id":2,"result":{"requiresOpenaiAuth":true,"account":{"type":"chatgpt","email":"a@example.invalid","planType":"pro"}}}"#,
        )?;
        // A notification and a line that is not JSON stand before the answer.
        fake.says(
            3,
            "{\"method\":\"account/rateLimits/updated\",\"params\":{}}\nnot json\n\
             {\"id\":3,\"result\":{\"rateLimits\":{\"primary\":{\"usedPercent\":62}}}}",
        )?;
        Ok(fake)
    }

    fn at(&self, part: &str) -> PathBuf {
        self.dir.path().join(part)
    }

    fn says(&self, reply: u8, line: &str) -> io::Result<()> {
        let file = self.at("bin").join(reply.to_string());
        fs::write(file, format!("{line}\n"))
    }

    fn silence(&self, reply: u8) -> io::Result<()> {
        fs::remove_file(self.at("bin").join(reply.to_string()))
    }

    fn ground(&self, limit: Duration) -> Ground {
        let tree = self.at("work tree");
        let shown = tree.display().to_string();
        let path = format!("{shown}:bin:{}:/usr/bin:/bin", self.at("bin").display());
        let env = [
            ("PATH", path.as_str()),
            ("PWD", shown.as_str()),
            ("OLDPWD", shown.as_str()),
            ("WRITFOLD_SESSION", SESSION),
            ("OPENAI_API_KEY", "sk-test-secret"),
            ("LANG", "C.UTF-8"),
        ];
        Ground {
            env: env.map(|(k, v)| (k.into(), v.into())).to_vec(),
            trees: vec![tree],
            folder: self.at("state/codex"),
            limit,
        }
    }

    fn pid(&self, name: &str) -> Option<i32> {
        let text = fs::read_to_string(self.at("bin").join(name)).ok()?;
        text.trim().parse().ok()
    }

    /// Whether the fake that ran last still runs.
    fn left(&self) -> bool {
        self.pid("pid").is_none_or(runs)
    }
}

/// Whether the process still runs: gone, or dead and only waiting to be
/// reaped, is not running.
fn runs(pid: i32) -> bool {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat"));
    stat.is_ok_and(|stat| {
        let after = stat.rsplit(')').next().unwrap_or_default();
        !after.trim_start().starts_with('Z')
    })
}

/// Whether `holds` came true within twenty seconds.
fn until(holds: impl Fn() -> bool) -> bool {
    let end = Instant::now() + LONG;
    while !holds() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    holds()
}

fn answered(codex: &Codex) -> Answer {
    codex.ask();
    until(|| !codex.asking());
    let kept = codex.kept().map(|kept| kept.answer);
    kept.unwrap_or_else(|| silent("nothing was kept"))
}

fn asked_of(fake: &Fake) -> Answer {
    answered(&Codex::at(fake.ground(LONG)))
}

/// The version and the reason of a silence; any other answer as the reason.
fn why(answer: Answer) -> (Option<String>, String) {
    match answer {
        Answer::Silent { version, why } => (version, why),
        other @ (Answer::Stated(_) | Answer::NotInstalled | Answer::Inside | Answer::SignedOut) => {
            (None, format!("not silent: {other:?}"))
        }
    }
}

#[test]
fn it_answers_and_is_told_nothing_of_the_session() -> TestResult {
    let fake = Fake::new("codex-answers")?;
    let answer = asked_of(&fake);
    let Answer::Stated(said) = answer else {
        return Err(format!("nothing was stated: {answer:?}").into());
    };
    assert_eq!(said.plan.as_deref(), Some("pro"));
    assert_eq!(said.windows.first().and_then(|w| w.used), Some(6_200));
    assert!(!fake.left(), "a process is left");

    let record = fs::read_to_string(fake.at("bin/record"))?;
    let lines: Vec<&str> = record.lines().collect();
    let folder = fake.at("state/codex").canonicalize()?;
    let cwd = format!("cwd {}", folder.display());
    assert_eq!(
        lines.get(..2),
        Some(["arg app-server", cwd.as_str()].as_slice())
    );
    for hidden in ["work tree", SESSION, "sk-test", "WRITFOLD_", "OPENAI"] {
        assert!(!record.contains(hidden), "{hidden} went out:\n{record}");
    }
    assert!(record.contains("LANG=C.UTF-8"), "the operator's own stays");
    let sent: Vec<&str> = (lines.iter())
        .filter(|line| line.starts_with('{'))
        .copied()
        .collect();
    let hello = format!(
        r#"{{"id":1,"method":"initialize","params":{{"clientInfo":{{"name":"writfold","version":"{}"}}}}}}"#,
        crate::VERSION
    );
    assert_eq!(
        sent,
        [
            hello.as_str(),
            r#"{"method":"initialized"}"#,
            r#"{"id":2,"method":"account/read","params":{"refreshToken":false}}"#,
            r#"{"id":3,"method":"account/rateLimits/read"}"#,
        ]
    );
    Ok(())
}

#[test]
fn what_it_does_not_say_is_said_in_words() -> TestResult {
    let fake = Fake::new("codex-words")?;
    fake.says(
        3,
        r#"{"id":3,"error":{"code":-32601,"message":"Method not found"}}"#,
    )?;
    let (version, words) = why(asked_of(&fake));
    assert_eq!(version.as_deref(), Some("0.174.0"));
    assert_eq!(words, "this version has no account/rateLimits/read");

    fake.says(
        3,
        r#"{"id":3,"error":{"code":1,"message":"backend says no"}}"#,
    )?;
    assert_eq!(
        why(asked_of(&fake)).1,
        "account/rateLimits/read: backend says no"
    );

    fake.says(3, r#"{"id":3,"result":{}}"#)?;
    let empty = Answer::Stated(Box::new(Asked {
        plan: Some("pro".to_owned()),
        account: Some(writfold_harness_view::usage::asked::Account(
            "a@example.invalid".to_owned(),
        )),
        ..Asked::default()
    }));
    assert_eq!(asked_of(&fake), empty);

    fake.says(
        2,
        r#"{"id":2,"result":{"requiresOpenaiAuth":true,"account":null}}"#,
    )?;
    assert_eq!(asked_of(&fake), Answer::SignedOut);

    fs::remove_file(fake.at("bin/codex"))?;
    let mut none = fake.ground(LONG);
    none.env = vec![("PATH".into(), fake.at("bin").into())];
    assert_eq!(answered(&Codex::at(none)), Answer::NotInstalled);
    Ok(())
}

/// A program in the work tree is not the operator's `codex`, wherever `PATH`
/// finds it.
#[test]
fn nothing_in_the_work_tree_is_run() -> TestResult {
    let fake = Fake::new("codex-tree")?;
    let planted = fake.at("work tree/codex");
    // A file of the project's own, as a clone would bring it.
    fs::copy(fake.at("bin/codex"), &planted)?;
    fs::remove_file(fake.at("bin/codex"))?;
    assert_eq!(asked_of(&fake), Answer::Inside);
    // Nor by a link from outside into it.
    std::os::unix::fs::symlink(&planted, fake.at("bin/codex"))?;
    assert_eq!(asked_of(&fake), Answer::Inside);
    Ok(())
}

// No test here may depend on how fast the machine is (#1101): a stand-in
// under load can take longer to start than a short limit lasts.

/// A `codex` that never answers is given up on at the limit, which is said.
#[test]
fn a_silent_codex_is_given_up_on_at_the_limit() -> TestResult {
    let fake = Fake::new("codex-silent")?;
    fake.silence(1)?;
    // Whether or not it had started by then, nothing was answered.
    let limit = Duration::from_millis(300);
    let (_, words) = why(answered(&Codex::at(fake.ground(limit))));
    assert_eq!(words, "no answer in 0.3 s");
    Ok(())
}

/// The limit stops a wrapper with the child it started. A limit that ran out
/// before the child's number was written proves nothing: the next is longer.
#[test]
fn the_limit_stops_a_hung_wrapper_with_its_child() -> TestResult {
    let fake = Fake::new("codex-limit")?;
    fs::write(fake.at("bin/hang"), "")?;
    let mut limit = Duration::from_millis(500);
    while limit <= LONG {
        let codex = Codex::at(fake.ground(limit));
        codex.ask();
        assert!(until(|| !codex.asking()), "the limit");
        if let Some(child) = fake.pid("child") {
            assert!(until(|| !runs(child)), "the child outlived the limit");
            assert!(!fake.left(), "a process is left");
            return Ok(());
        }
        limit *= 2;
    }
    Err("the stand-in never started its child".into())
}

/// Asking returns at once, one process serves one question, and the
/// session's end stops the whole group.
#[test]
fn the_sessions_end_stops_a_hung_wrapper_with_its_child() -> TestResult {
    let fake = Fake::new("codex-hung")?;
    fs::write(fake.at("bin/hang"), "")?;
    let codex = Codex::at(fake.ground(LONG));
    codex.ask();
    codex.ask();
    // It hangs, so an `ask` that waited would be back only after the limit.
    assert!(codex.asking(), "asking waited");
    assert!(until(|| fake.pid("child").is_some()), "it did not start");
    let parent = fake.pid("pid").ok_or("it did not run")?;
    let child = fake.pid("child").ok_or("no child")?;
    assert_eq!(codex.answers(), 0);
    drop(codex);
    assert!(
        until(|| !runs(parent) && !runs(child)),
        "something outlived the session"
    );
    Ok(())
}

/// A question that fails leaves the numbers an earlier one stated, with
/// their time. Break: keep only the newest answer.
#[test]
fn a_failed_question_keeps_the_numbers() -> TestResult {
    let fake = Fake::new("codex-keeps")?;
    let codex = Codex::at(fake.ground(LONG));
    let first = answered(&codex);
    let numbers = (codex.stated()).ok_or_else(|| format!("nothing was stated: {first:?}"))?;
    assert_eq!(first, Answer::Stated(numbers.1.clone()));
    fake.says(
        3,
        r#"{"id":3,"error":{"code":1,"message":"backend says no"}}"#,
    )?;
    assert_ne!(answered(&codex), first);
    assert_eq!(codex.stated(), Some(numbers));
    Ok(())
}

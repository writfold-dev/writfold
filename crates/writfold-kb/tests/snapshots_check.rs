//! `writfold kb snapshots check` (#1621) and `observe --snapshot` confirmation
//! tests (#1618): exercises every verdict, refusal, credential rule, lifetime
//! check, symlink check, mistitled check, and JSON/check.json shape.
mod checklist;
mod support;

use checklist::put;
use std::path::PathBuf;
use support::{TestResult, git, world};
use writfold_kb::Verb;
use writfold_kb::store::snapshots_check::{Check, ReportPick, SnapshotsVerb};
use writfold_kb::write::Write;
use writfold_kb::write::observe::Observe;
use writfold_kb::write::run::{Checkpoint, NewRun};
use writfold_sources::instant;
use writfold_sources::snapshot::{CheckReport, sha256_hex};

struct Fixture {
    w: support::World,
    store: PathBuf,
    owed: PathBuf,
}

impl Fixture {
    fn new() -> TestResult<Self> {
        let w = world(&[])?;
        let store = w.base.join("crawl-store");
        std::fs::create_dir_all(&store)?;
        git(&store, &["init", "-q", "-b", "main"])?;
        git(&store, &["config", "user.email", "t@example.invalid"])?;
        git(&store, &["config", "user.name", "t"])?;
        put(&store.join(".gitattributes"), "* -text -filter\n")?;
        git(&store, &["add", ".gitattributes"])?;
        git(&store, &["commit", "-q", "-m", "init"])?;
        let url = format!("file://{}", store.display());
        git(&store, &["remote", "add", "origin", &url])?;
        put(
            &w.kb.join(".writfold/stores/crawl-store.toml"),
            &format!(
                "schema = \"writfold-store/1\"\nname = \"crawl-store\"\nurl = \"{url}\"\nrole = \"attached\"\npaths = [\"{}\"]\n",
                store.display()
            ),
        )?;
        put(
            &w.kb.join(".writfold/sources/web.toml"),
            "schema = \"writfold-source/1\"\nkind = \"web\"\nfreshness = \"ttl\"\ndefault_ttl = \"1d\"\nrequired = [\"url\"]\n",
        )?;
        let owed = w.base.join("crawl.owed");
        Ok(Self { w, store, owed })
    }

    fn commit(&self, msg: &str) -> TestResult {
        git(&self.store, &["add", "-A"])?;
        git(&self.store, &["commit", "-q", "-m", msg])?;
        Ok(())
    }

    fn write_copy(
        &self,
        rel: &str,
        body: &[u8],
        source: &str,
        locator: &str,
        taken: &str,
    ) -> TestResult<String> {
        let sha = sha256_hex(body);
        let full = self.store.join("crawl").join(rel);
        if let Some(p) = full.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(&full, body)?;
        let base = full.file_name().ok_or("base")?.to_string_lossy();
        let rec = format!(
            "{{\"schema\":\"writfold-snapshot/1\",\"file\":\"{base}\",\"sha256\":\"{sha}\",\"bytes\":{},\"source\":\"{source}\",\"locator\":\"{locator}\",\"status\":\"ok\",\"taken\":\"{taken}\",\"by\":\"test 1.0\",\"fetch\":{{\"media_type\":\"text/plain\",\"etag\":\"\\\"e1\\\"\"}}}}\n",
            body.len()
        );
        std::fs::write(format!("{}.snapshot.json", full.display()), rec)?;
        Ok(sha)
    }

    fn check(
        &self,
        pick: ReportPick,
        allow_withheld: bool,
        out: Option<PathBuf>,
        now: i64,
    ) -> TestResult<(String, u8)> {
        let mut req = self
            .w
            .request(Verb::Snapshots(SnapshotsVerb::Check(Box::new(Check {
                store: "crawl-store".into(),
                rev: None,
                report: pick,
                owed: self.owed.clone(),
                in_dir: Some("crawl".into()),
                allow_withheld,
                out,
            }))));
        req.now = Some(now);
        self.w.run(&req)
    }
}

#[test]
fn whole_confirmed_and_reused_pass_with_source_citations_and_check_json() -> TestResult {
    let f = Fixture::new()?;
    let sha = f.write_copy(
        "blobs/a/body.txt",
        b"limit 10\n",
        "web",
        "https://example.org/a",
        "2026-12-20T09:00:00Z",
    )?;
    // Confirmation record at 2026-12-26T09:00:12Z
    let conf = format!(
        "{{\"schema\":\"writfold-snapshot/1\",\"file\":\"body.txt\",\"sha256\":\"{sha}\",\"bytes\":9,\"source\":\"web\",\"locator\":\"https://example.org/a\",\"status\":\"ok\",\"taken\":\"2026-12-26T09:00:12Z\",\"by\":\"test 1.0\",\"fetch\":{{\"media_type\":\"text/plain\",\"etag\":\"\\\"e1\\\"\",\"confirmed\":\"not-modified\"}},\"tool\":{{\"k\":1}}}}\n"
    );
    put(
        &f.store
            .join("crawl/blobs/a/body.txt.20261226T090012Z.snapshot.json"),
        &conf,
    )?;
    let report = format!(
        "{{\"schema\":\"writfold-crawl-report/2\",\"by\":\"test 1.0\",\"started\":\"2026-12-26T09:00:00Z\",\"ended\":\"2026-12-26T09:00:41Z\",\"stop\":\"done\",\"claimed\":\"whole\",\"outcomes\":[{{\"source\":\"web\",\"locator\":\"https://example.org/a\",\"outcome\":\"confirmed\",\"file\":\"blobs/a/body.txt\",\"sha256\":\"{sha}\",\"seen\":\"2026-12-26T09:00:12Z\"}}],\"left\":[],\"findings\":[]}}\n"
    );
    put(
        &f.store.join("crawl/reports/20261226T090000Z-a1.json"),
        &report,
    )?;
    f.commit("confirmed")?;
    put(&f.owed, "web https://example.org/a\n")?;

    let now = instant::parse("2026-12-26T10:00:00Z").ok_or("now")?;
    let out = f.w.base.join("check.json");
    let (text, code) = f.check(
        ReportPick::Newest("crawl/reports".into()),
        false,
        Some(out.clone()),
        now,
    )?;
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("handin=whole"), "{text}");
    assert!(
        text.contains(
            "\u{27e6}cite kind=web url=https://example.org/a seen=2026-12-26T09:00Z\u{27e7}"
        ),
        "{text}"
    );
    let parsed = CheckReport::parse(&std::fs::read(&out)?)?;
    assert_eq!(parsed.handin, "whole");
    assert_eq!((parsed.owed, parsed.answered), (1, 1));

    // Past the 1d KB lifetime (2026-12-28): stale copy never passes -> exit 2.
    let late = instant::parse("2026-12-28T00:00:00Z").ok_or("late")?;
    let (text_late, code_late) = f.check(
        ReportPick::Newest("crawl/reports".into()),
        false,
        None,
        late,
    )?;
    assert_eq!(code_late, 2, "{text_late}");
    assert!(
        text_late.contains("handin=incomplete") && text_late.contains("!stale"),
        "{text_late}"
    );
    Ok(())
}

fn setup_law_cases(f: &Fixture) -> TestResult {
    let sha = sha256_hex(b"secret\n");
    let r_withheld = format!(
        "{{\"schema\":\"writfold-crawl-report/2\",\"by\":\"t\",\"started\":\"2026-12-26T09:00:00Z\",\"ended\":\"2026-12-26T09:00:10Z\",\"stop\":\"done\",\"claimed\":\"whole\",\"outcomes\":[{{\"source\":\"web\",\"locator\":\"https://example.org/big\",\"outcome\":\"withheld\",\"sha256\":\"{sha}\",\"seen\":\"2026-12-26T09:00:05Z\",\"reason\":\"over cap\"}}],\"left\":[],\"findings\":[]}}\n"
    );
    put(
        &f.store.join("crawl/reports/20261226T090000Z-w.json"),
        &r_withheld,
    )?;
    let r_gone = "{\"schema\":\"writfold-crawl-report/2\",\"by\":\"t\",\"started\":\"2026-12-26T09:00:00Z\",\"ended\":\"2026-12-26T09:00:10Z\",\"stop\":\"done\",\"claimed\":\"gone\",\"outcomes\":[{\"source\":\"web\",\"locator\":\"https://example.org/big\",\"outcome\":\"gone\",\"reason\":\"status 404\"}],\"left\":[],\"findings\":[]}\n";
    put(
        &f.store.join("crawl/reports/20261226T090000Z-g.json"),
        r_gone,
    )?;
    let r_find = format!(
        "{{\"schema\":\"writfold-crawl-report/2\",\"by\":\"t\",\"started\":\"2026-12-26T09:00:00Z\",\"ended\":\"2026-12-26T09:00:10Z\",\"stop\":\"done\",\"claimed\":\"whole\",\"outcomes\":[{{\"source\":\"web\",\"locator\":\"https://example.org/big\",\"outcome\":\"withheld\",\"sha256\":\"{sha}\",\"seen\":\"2026-12-26T09:00:05Z\"}}],\"left\":[],\"findings\":[{{\"check\":\"c\",\"source\":\"web\",\"locator\":\"https://example.org/big\",\"blocking\":true,\"text\":\"bad\"}}]}}\n"
    );
    put(
        &f.store.join("crawl/reports/20261226T090000Z-f.json"),
        &r_find,
    )?;
    let r_disagree = r_withheld.replace("\"claimed\":\"whole\"", "\"claimed\":\"incomplete\"");
    put(
        &f.store.join("crawl/reports/20261226T090000Z-d.json"),
        &r_disagree,
    )?;
    f.commit("cases")
}

#[test]
fn withheld_gone_findings_claims_and_empty_owed_obey_every_law() -> TestResult {
    let f = Fixture::new()?;
    let now = instant::parse("2026-12-26T10:00:00Z").ok_or("now")?;
    setup_law_cases(&f)?;
    put(&f.owed, "web https://example.org/big\n")?;
    let check_path = |p: &str, allow: bool| f.check(ReportPick::Path(p.into()), allow, None, now);

    let (w_text, w_code) = check_path("crawl/reports/20261226T090000Z-w.json", false)?;
    assert_eq!(w_code, 2, "{w_text}");
    assert!(w_text.contains("answered=0"), "{w_text}");
    assert_eq!(
        check_path("crawl/reports/20261226T090000Z-w.json", true)?.1,
        0
    );

    let (gone_text, gone_code) = check_path("crawl/reports/20261226T090000Z-g.json", false)?;
    assert_eq!(gone_code, 1, "{gone_text}");
    assert!(
        gone_text.contains("drop it from the list, or change what cites it"),
        "{gone_text}"
    );

    let (find_text, find_code) = check_path("crawl/reports/20261226T090000Z-f.json", true)?;
    assert_eq!(find_code, 1, "{find_text}");
    assert!(find_text.contains("handin=violated"), "{find_text}");

    let (dis_text, dis_code) = check_path("crawl/reports/20261226T090000Z-d.json", true)?;
    assert_eq!(dis_code, 2, "{dis_text}");
    assert!(
        dis_text.contains("handin=whole") && dis_text.contains("claimed=incomplete"),
        "{dis_text}"
    );

    put(&f.owed, "")?;
    assert_eq!(
        check_path("crawl/reports/20261226T090000Z-w.json", true)?.1,
        2
    );
    Ok(())
}

fn setup_bad_cases(f: &Fixture) -> TestResult {
    let sha = f.write_copy(
        "blobs/x/body.txt",
        b"ok\n",
        "web",
        "https://example.org/x",
        "2026-12-26T09:00:00Z",
    )?;
    let good_body = format!(
        "{{\"schema\":\"writfold-crawl-report/2\",\"by\":\"t\",\"started\":\"2026-12-26T09:00:00Z\",\"ended\":\"2026-12-26T09:00:05Z\",\"stop\":\"done\",\"claimed\":\"whole\",\"outcomes\":[{{\"source\":\"web\",\"locator\":\"https://example.org/x\",\"outcome\":\"kept\",\"file\":\"blobs/x/body.txt\",\"sha256\":\"{sha}\",\"seen\":\"2026-12-26T09:00:00Z\"}}],\"left\":[],\"findings\":[]}}\n"
    );
    put(
        &f.store.join("crawl/reports/20261226T080000Z-bad.json"),
        &good_body,
    )?;
    let dup = format!(
        "{{\"schema\":\"writfold-crawl-report/2\",\"by\":\"t\",\"started\":\"2026-12-26T09:00:00Z\",\"ended\":\"2026-12-26T09:00:05Z\",\"stop\":\"done\",\"claimed\":\"whole\",\"outcomes\":[{{\"source\":\"web\",\"locator\":\"https://example.org/x\",\"outcome\":\"kept\",\"file\":\"blobs/x/body.txt\",\"sha256\":\"{sha}\",\"seen\":\"2026-12-26T09:00:00Z\"}},{{\"source\":\"web\",\"locator\":\"https://example.org/x\",\"outcome\":\"kept\",\"file\":\"blobs/x/body.txt\",\"sha256\":\"{sha}\",\"seen\":\"2026-12-26T09:00:00Z\"}}],\"left\":[],\"findings\":[]}}\n"
    );
    put(
        &f.store.join("crawl/reports/20261226T090000Z-dup.json"),
        &dup,
    )?;
    std::os::unix::fs::symlink("body.txt", f.store.join("crawl/blobs/x/link.txt"))?;
    put(
        &f.store.join("crawl/reports/20261226T090000Z-sym.json"),
        &good_body.replace("blobs/x/body.txt", "blobs/x/link.txt"),
    )?;
    let bad_sha = f.write_copy(
        "blobs/bad/body.txt",
        b"ok\n",
        "web",
        "https://example.org/bad",
        "2026-12-26T09:00:00Z",
    )?;
    let bad_rec = f.store.join("crawl/blobs/bad/body.txt.snapshot.json");
    std::fs::write(
        &bad_rec,
        std::fs::read_to_string(&bad_rec)?
            .replace("\"etag\":", "\"authorization\":\"Bearer x\",\"etag\":"),
    )?;
    let bad_fetch = format!(
        "{{\"schema\":\"writfold-crawl-report/2\",\"by\":\"t\",\"started\":\"2026-12-26T09:00:00Z\",\"ended\":\"2026-12-26T09:00:05Z\",\"stop\":\"done\",\"claimed\":\"whole\",\"outcomes\":[{{\"source\":\"web\",\"locator\":\"https://example.org/bad\",\"outcome\":\"kept\",\"file\":\"blobs/bad/body.txt\",\"sha256\":\"{bad_sha}\",\"seen\":\"2026-12-26T09:00:00Z\"}}],\"left\":[],\"findings\":[]}}\n"
    );
    put(
        &f.store.join("crawl/reports/20261226T090000Z-fetch.json"),
        &bad_fetch,
    )?;
    let user_rep = "{\"schema\":\"writfold-crawl-report/2\",\"by\":\"t\",\"started\":\"2026-12-26T09:00:00Z\",\"ended\":\"2026-12-26T09:00:05Z\",\"stop\":\"done\",\"claimed\":\"whole\",\"outcomes\":[{\"source\":\"web\",\"locator\":\"https://u:p@example.org/x\",\"outcome\":\"withheld\",\"sha256\":\"0000000000000000000000000000000000000000000000000000000000000000\"}],\"left\":[],\"findings\":[]}\n";
    put(
        &f.store.join("crawl/reports/20261226T090000Z-user.json"),
        user_rep,
    )?;
    put(
        &f.store.join("crawl/mixed/20261226T090000Z-ok.json"),
        &good_body,
    )?;
    put(&f.store.join("crawl/mixed/stray.txt"), "hi\n")?;
    f.commit("bad cases")
}

#[test]
fn mistitled_symlink_bad_fetch_userinfo_and_dup_keys_exit_3() -> TestResult {
    let f = Fixture::new()?;
    let now = instant::parse("2026-12-26T10:00:00Z").ok_or("now")?;
    setup_bad_cases(&f)?;
    put(&f.owed, "web https://example.org/x\n")?;
    for path in [
        "crawl/reports/20261226T080000Z-bad.json",
        "crawl/reports/20261226T090000Z-dup.json",
        "crawl/reports/20261226T090000Z-sym.json",
        "crawl/reports/20261226T090000Z-user.json",
    ] {
        let (t, c) = f.check(ReportPick::Path(path.into()), true, None, now)?;
        assert_eq!(c, 3, "{path}: {t}");
    }
    put(&f.owed, "web https://example.org/bad\n")?;
    let (f_text, f_code) = f.check(
        ReportPick::Path("crawl/reports/20261226T090000Z-fetch.json".into()),
        false,
        None,
        now,
    )?;
    assert_eq!(f_code, 3, "{f_text}");
    assert!(
        f_text.contains("unsound=1") && f_text.contains("!unsound"),
        "{f_text}"
    );
    put(&f.owed, "web https://example.org/x\n")?;
    assert_eq!(
        f.check(ReportPick::Newest("crawl/mixed".into()), false, None, now)?
            .1,
        3
    );
    Ok(())
}

#[test]
fn observe_snapshot_picks_newest_confirmation_record() -> TestResult {
    let f = Fixture::new()?;
    let sha = f.write_copy(
        "blobs/p/page.txt",
        b"confirmed body\n",
        "web",
        "https://example.org/p",
        "2026-11-01T09:00:00Z",
    )?;
    let conf = format!(
        "{{\"schema\":\"writfold-snapshot/1\",\"file\":\"page.txt\",\"sha256\":\"{sha}\",\"bytes\":15,\"source\":\"web\",\"locator\":\"https://example.org/p\",\"status\":\"ok\",\"taken\":\"2026-11-09T15:00:00Z\",\"by\":\"test 1.0\",\"fetch\":{{\"confirmed\":\"same-bytes\"}}}}\n"
    );
    put(
        &f.store
            .join("crawl/blobs/p/page.txt.20261109T150000Z.snapshot.json"),
        &conf,
    )?;
    f.commit("with conf")?;
    let start = Checkpoint {
        run: None,
        new_run: Some(NewRun {
            project: "demo".into(),
            task: "obs".into(),
            mode: None,
            key: None,
        }),
        note: "start".into(),
        artifacts: Vec::new(),
    };
    assert_eq!(
        f.w.run(&f.w.request(Verb::Write(Write::Checkpoint(start))))?
            .1,
        0
    );
    let obs = Observe {
        snapshot: Some(
            f.store
                .join("crawl/blobs/p/page.txt")
                .to_string_lossy()
                .into_owned(),
        ),
        ..Observe::default()
    };
    let (text, code) = f.w.run(&f.w.request(Verb::Write(Write::Observe(obs))))?;
    assert_eq!(code, 0, "{text}");
    let rel = text
        .lines()
        .find_map(|l| l.strip_prefix("# note: recorded ")?.split(' ').next())
        .ok_or("missing recorded path")?;
    let recorded = std::fs::read_to_string(f.w.kb.join(rel))?;
    assert!(
        recorded.contains("seen=2026-11-09T15:00Z"),
        "observe must pick confirmation time:\n{recorded}"
    );
    Ok(())
}

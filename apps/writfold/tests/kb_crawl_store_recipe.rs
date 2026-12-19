//! Run the published crawl-store recipe (#414) against the offline stand-in.
//! The gate's answer, the age of the source and the reachability of the
//! stored copy are three different things.
use std::path::Path;
use std::process::Command;

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn rehearse() -> Result<String> {
    let dir = std::env::temp_dir().join(format!("writfold-crawl-store-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let bin = Path::new(env!("CARGO_BIN_EXE_writfold"))
        .parent()
        .ok_or("no binary directory")?;
    let out = Command::new("sh")
        .arg(root.join("docs/guide/recipes/crawl-store.sh"))
        .arg(&dir)
        .env(
            "PATH",
            format!("{}:{}", bin.display(), std::env::var("PATH")?),
        )
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()?;
    let _ = std::fs::remove_dir_all(&dir);
    let text =
        String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{text}");
    Ok(text)
}

#[test]
fn a_fresh_crawl_store_pin_does_not_revive_an_expired_source() -> Result {
    let text = rehearse()?;
    let section = |title: &str| {
        text.split("\n## ")
            .find(|s| s.starts_with(title))
            .unwrap_or_default()
    };
    let reports = section("reports kept");
    for (code, expected) in [
        (0, "[satisfied] mechanical pass"),
        (1, "[failed] mechanical fail"),
        (2, "[unknown] mechanical unknown"),
        (3, "[failed] mechanical fail"),
    ] {
        let got = section(&format!("crawler exit {code}"));
        assert!(
            got.contains(&format!("{expected} exit={code}")),
            "crawler exit {code}: expected {expected} (exit 2 is unknown, not failed)\n{got}"
        );
        assert!(reports.contains(&format!("\"exit\":{code},")), "{reports}");
    }
    let edited = section("only the config changed");
    assert!(edited.contains("sources-crawled [stale]"), "{edited}");
    let moved = section("after reorganising");
    assert!(
        moved.contains("2 of 2 checked citation(s) found fresh"),
        "{moved}"
    );
    let aged = section("an expired source");
    assert!(
        aged.contains("web:https://example.invalid/limits [expired]"),
        "{aged}"
    );
    assert!(
        aged.contains("found fresh: code:crawl-store:crawl/snapshots/"),
        "{aged}"
    );
    assert!(aged.contains("checked=2 stale=1 unverifiable=0"), "{aged}");
    let lost = section("delete the only branch");
    assert!(
        lost.contains("[gone]") && lost.contains("reached by no ref"),
        "{lost}"
    );
    Ok(())
}

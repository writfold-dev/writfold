//! Actual adapter bytes, not a broker or a permission to call out. The
//! expected interval and content come from the fixture, not the renderer.
use super::{ID, Observed, Pending, TestResult, check_read, exercise};
use std::sync::atomic::AtomicBool;
use writfold_core::guard::Fact::Met;
use writfold_core::native::read::{Range, Stop, extent};
use writfold_domain::ByteCount;
use writfold_runtime::fs::{ContainedRoot, RelativePath};
use writfold_runtime::git::GitRepository;
use writfold_sources::read_contract::{Limit, Response, project, request, response};

const ARGS: &[u8] = br#"{"path":"src/retry.rs","start":2,"lines":1}"#;
const GOLD: &[u8] = b"pub fn retry() {\n    let attempts = 5;\n    backoff(attempts);\n}\n";

fn faithful(reply: &[u8]) -> std::result::Result<bool, Box<dyn std::error::Error>> {
    let Response::Text {
        text,
        begin,
        end,
        size,
        limit,
    } = response(reply)?
    else {
        return Ok(false);
    };
    let stop = match limit {
        Limit::Eof => Stop::Eof,
        Limit::Lines => Stop::Lines,
        Limit::Bytes => Stop::Bytes,
    };
    let want = Range {
        begin: 17,
        end: 39,
        stop: Stop::Lines,
    };
    let actual = Range {
        begin: begin.try_into()?,
        end: end.try_into()?,
        stop,
    };
    Ok(extent(
        GOLD,
        want,
        Some(actual),
        size.try_into()?,
        text.as_bytes(),
    ))
}

#[test]
fn a_correct_contract_is_not_a_source_comparison() -> TestResult {
    exercise(|w, target, binding| {
        std::fs::write(w.code.join("src/retry.rs"), b"uncommitted replacement\n")?;
        let pending = Pending::capture(binding, ID, ARGS);
        let commit = binding.commit();
        let repo = GitRepository::admit(
            ContainedRoot::open(w.code.join(".git"))?,
            commit.format(),
            ByteCount::new(65_536)?,
        )?;
        let path = RelativePath::new(request(ARGS)?.path)?;
        let blob = repo.read_path(
            &target.git.admit()?,
            commit,
            &path,
            writfold_kb::workspace::budgets()?,
            &AtomicBool::new(false),
        )?;
        assert_eq!(blob.bytes(), GOLD);
        let correct = project(ARGS, blob.bytes())?;
        let changed = std::str::from_utf8(&correct)?.replace("attempts = 5", "attempts = 3");
        for (bytes, matches) in [(correct.as_slice(), true), (changed.as_bytes(), false)] {
            let observed = Observed::capture(binding, ID, ARGS, bytes);
            let check = check_read(target, &pending, Some(&observed), Some(ARGS), Some(bytes));
            assert_eq!(check.verdict, Met, "{check:?}");
            assert_eq!(faithful(bytes)?, matches);
        }
        Ok(())
    })
}

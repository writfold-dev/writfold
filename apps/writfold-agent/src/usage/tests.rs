//! The record of use (#883): what a line holds, that lines of two processes
//! stay whole, that a cut line costs only itself, that a failed write is
//! told and nothing more, and that folding keeps the sums.
use super::{fold::folded, line::Line, read::read, *};
use std::process::Command;

fn scratch(name: &str) -> writfold_runtime::testdir::Dir {
    writfold_runtime::testdir::Dir::new(&format!("usage-{name}"))
        .unwrap_or_else(|_| std::process::abort())
}

fn used(input: Option<u64>, cached: Option<u64>, output: Option<u64>) -> Used {
    Used {
        total: None,
        input,
        cached,
        output,
        written: None,
        after: None,
    }
}

fn line(at: u64, day: &str, model: &str, counts: Used) -> Line {
    Line::response(at, day.to_owned(), "plan", model, counts, None)
}

fn text(dir: &Path, month: &str) -> String {
    fs::read_to_string(dir.join(format!("{month}.jsonl"))).unwrap_or_default()
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).map_or(0, |held| held.permissions().mode() & 0o777)
}

#[test]
fn a_line_holds_the_day_the_provider_the_model_and_what_was_reported() {
    let dir = scratch("line");
    let at = dir.path().join("usage");
    let record = Record::at(at.clone());
    let full = used(Some(900), Some(800), Some(20));
    record.put(&line(5, "2026-12-22", "m-1", full));
    record.put(&line(6, "2026-12-22", "m-1", used(None, None, Some(0))));
    assert_eq!(record.failed(), None);
    assert_eq!(
        text(&at, "2026-12"),
        concat!(
            "{\"schema\":\"writfold-usage/1\"}\n",
            r#"{"at":5,"cached":800,"day":"2026-12-22","in":900,"model":"m-1","out":20,"provider":"openai","via":"plan"}"#,
            "\n",
            r#"{"at":6,"day":"2026-12-22","model":"m-1","out":0,"provider":"openai","via":"plan"}"#,
            "\n",
        )
    );
    assert_eq!(mode(&at), 0o700);
    assert_eq!(mode(&at.join("2026-12.jsonl")), 0o600);
    let long = line(1, "2026-12-22", &"x".repeat(10_000), full);
    assert!(long.written().len() < 4096);
}

#[test]
fn the_place_is_the_state_directory_and_off_writes_nothing() {
    let home = Path::new("/home/u");
    let state = |value: &str| place(Some(value.into()), Some(home));
    assert_eq!(state("/state"), Some("/state/writfold/usage".into()));
    let fallback = Some("/home/u/.local/state/writfold/usage".into());
    assert_eq!(state("relative"), fallback);
    assert_eq!(place(None, Some(home)), fallback);
    assert_eq!(place(None, None), None);
    let off = Record::default();
    off.add("key", "m", used(Some(1), None, Some(1)), None);
    assert_eq!(off.failed(), None);
}

/// The child of the test below: it appends to the directory it is told.
#[test]
fn appends_for_another_process() {
    let Some(dir) = std::env::var_os("WRITFOLD_TEST_APPEND") else {
        return;
    };
    let record = Record::at(dir.into());
    let name = "m".repeat(200);
    for n in 0..400 {
        record.put(&line(n, "2026-12-22", &name, used(Some(n), None, Some(1))));
    }
    assert_eq!(record.failed(), None);
}

/// Sessions that make the month's file and write it at once leave one
/// header and only whole lines.
#[test]
fn processes_appending_at_once_leave_only_whole_lines() {
    let dir = scratch("two");
    let at = dir.path().join("usage");
    let child = || {
        Command::new(std::env::current_exe()?)
            .args(["usage::tests::appends_for_another_process", "--exact"])
            .env("WRITFOLD_TEST_APPEND", &at)
            .stdout(std::process::Stdio::null())
            .spawn()
    };
    let children: Vec<_> = (0..4).filter_map(|_| child().ok()).collect();
    assert_eq!(children.len(), 4);
    for mut child in children {
        assert!(child.wait().is_ok_and(|status| status.success()));
    }
    let written = text(&at, "2026-12");
    // An empty line is where one looked while another was writing.
    let rows: Vec<&str> = written.lines().filter(|row| !row.is_empty()).collect();
    assert_eq!(rows.first(), Some(&HEADER));
    assert_eq!(rows.len(), 1 + 4 * 400);
    assert!(rows[1..].iter().all(|row| Line::read(row).is_some()));
}

#[test]
fn a_cut_line_is_skipped_and_counted_and_the_next_is_read() {
    let dir = scratch("torn");
    let at = dir.path().join("usage");
    let record = Record::at(at.clone());
    let one = used(Some(10), None, Some(1));
    record.put(&line(1, "2026-12-22", "m", one));
    let month = at.join("2026-12.jsonl");
    let mut file = OpenOptions::new().append(true).open(month).ok();
    let cut = file
        .as_mut()
        .map(|f| f.write_all(b"{\"at\":2,\"day\":\"20"));
    assert!(cut.is_some_and(|done| done.is_ok()));
    record.put(&line(3, "2026-12-22", "m", one));
    let got = read(&at, "2026-12-22").unwrap_or_default();
    assert_eq!(got.torn, 1);
    assert_eq!(got.models.get("m").map(|m| m.sums.requests), Some(2));
    assert_eq!(got.first.as_deref(), Some("2026-12-22"));
}

/// Takes `room` bytes of a line and no more, as a full disk does.
struct Full {
    room: usize,
}

impl Write for Full {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.room == 0 {
            return Err(io::ErrorKind::StorageFull.into());
        }
        Ok(bytes.len().min(self.room))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_failed_write_is_told_and_the_next_one_clears_it() {
    let dir = scratch("failed");
    let one = line(1, "2026-12-22", "m", used(Some(1), None, Some(1)));
    let told = |at: &Path| {
        let record = Record::at(at.to_path_buf());
        record.put(&one);
        record.failed().unwrap_or_default()
    };
    // A file where a folder should be, and a folder where the file should.
    let plain = dir.path().join("plain");
    fs::write(&plain, "x").ok();
    assert!(!told(&plain.join("usage")).is_empty());
    let folder = dir.path().join("folder");
    fs::create_dir_all(folder.join("2026-12.jsonl")).ok();
    assert_eq!(told(&folder), "the month's file is not a file");
    // A directory that cannot be written; a superuser can write it anyway.
    let closed = dir.path().join("closed");
    fs::create_dir_all(&closed).ok();
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o500)).ok();
    if File::create(closed.join("probe")).is_err() {
        assert!(!told(&closed.join("usage")).is_empty());
    }
    fs::set_permissions(&closed, fs::Permissions::from_mode(0o700)).ok();
    // A full disk, and one that takes only part of the line.
    for room in [0, 7] {
        let why = whole(&mut Full { room }, "a line of the record\n");
        assert!(why.is_err(), "{room}");
    }
    let newer = dir.path().join("newer");
    fs::create_dir_all(&newer).ok();
    fs::write(
        newer.join("2026-12.jsonl"),
        "{\"schema\":\"writfold-usage/2\"}\n",
    )
    .ok();
    assert!(told(&newer).contains("not written by this version"));
    let record = Record::at(dir.path().join("plain/usage"));
    record.put(&one);
    assert!(record.failed().is_some());
    let ok = Record {
        dir: Some(dir.path().join("fine")),
        ..record.clone()
    };
    ok.put(&one);
    assert_eq!(record.failed(), None);
}

/// A small generator: the same lines on every run.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    fn count(&mut self) -> Option<u64> {
        (self.below(4) > 0).then(|| self.below(10_000))
    }
}

fn some_lines(rng: &mut Rng, month: &str) -> Vec<Line> {
    (0..rng.below(30))
        .map(|at| {
            let day = format!("{month}-{:02}", 1 + rng.below(4));
            let model = ["a", "b"][usize::from(rng.below(2) == 0)];
            let counts = used(rng.count(), rng.count(), rng.count());
            line(at, &day, model, counts)
        })
        .collect()
}

/// Folding keeps every sum by day and model and the count of responses with
/// no usage report: in memory, and through the file.
#[test]
fn folding_keeps_the_sums() {
    let dir = scratch("fold");
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for case in 0..200 {
        let lines = some_lines(&mut rng, "2026-09");
        let at = dir.path().join(format!("case-{case}"));
        let record = Record::at(at.clone());
        // The first write of a run folds, so each line is its own run.
        lines.iter().for_each(|one| Record::at(at.clone()).put(one));
        let before = read(&at, "2026-12-22").unwrap_or_default();
        record.put(&line(99, "2026-12-22", "c", used(Some(1), None, None)));
        let mut after = read(&at, "2026-12-22").unwrap_or_default();
        after.models.remove("c");
        after.days.remove("2026-12-22");
        assert_eq!(before.models.get("a"), after.models.get("a"), "{case}");
        assert_eq!(before.models.get("b"), after.models.get("b"), "{case}");
        let mut days = before.days.clone();
        days.remove("2026-12-22");
        assert_eq!(days, after.days, "{case}");
        let small = folded(&lines);
        assert_eq!(folded(&small), small, "folding again changes nothing");
        let rows = text(&at, "2026-09").lines().count();
        assert!(rows <= 1 + 4 * 2, "{case}: {rows} rows");
    }
}

/// The month before this one stays as written; older ones are folded, and a
/// cut line of theirs is still counted.
#[test]
fn only_months_before_the_previous_one_are_folded() {
    let dir = scratch("months");
    let at = dir.path().join("usage");
    let one = used(Some(1), None, Some(1));
    for day in ["2026-10-01", "2026-11-01"] {
        let record = Record::at(at.clone());
        record.put(&line(1, day, "m", one));
        record.put(&line(2, day, "m", one));
    }
    let mut old = OpenOptions::new()
        .append(true)
        .open(at.join("2026-10.jsonl"))
        .ok();
    assert!(
        old.as_mut()
            .is_some_and(|f| f.write_all(b"{\"at\"").is_ok())
    );
    Record::at(at.clone()).put(&line(3, "2026-12-01", "m", one));
    assert_eq!(text(&at, "2026-11").lines().count(), 3);
    assert_eq!(text(&at, "2026-10").lines().count(), 3, "header, sum, cut");
    let got = read(&at, "2026-12-01").unwrap_or_default();
    assert_eq!((got.torn, got.models["m"].sums.requests), (1, 5));
    assert_eq!(got.models["m"].days.len(), 3);
}

#[test]
fn a_year_of_days_and_the_whole_record_of_models() {
    let dir = scratch("span");
    let at = dir.path().join("usage");
    let counts = used(Some(5), Some(2), None);
    for day in ["2025-12-23", "2025-12-24"] {
        Record::at(at.clone()).put(&line(1, day, "m", counts));
    }
    let got = read(&at, "2026-12-22").unwrap_or_default();
    assert_eq!(got.days.keys().collect::<Vec<_>>(), ["2025-12-24"]);
    assert_eq!(got.models["m"].sums.requests, 2);
    assert_eq!(got.first.as_deref(), Some("2025-12-23"));
    let none = read(&dir.path().join("none"), "2026-12-22");
    assert_eq!(none.unwrap_or_default(), Default::default());
}

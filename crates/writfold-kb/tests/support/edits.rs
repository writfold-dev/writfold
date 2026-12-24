//! Seeded random edits of a test KB: what the index's equality tests
//! share (`refresh.rs`, `index_view.rs`).
use super::{TestResult, World, git};
use std::path::Path;

/// A deterministic generator (xorshift64*).
pub struct Rng(pub u64);

impl Rng {
    pub fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let value = self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11;
        usize::try_from(value % bound.max(1) as u64).unwrap_or(0)
    }

    pub fn pick<'a>(&mut self, items: &'a [String]) -> Option<&'a String> {
        (!items.is_empty()).then(|| &items[self.below(items.len())])
    }
}

const NAMES: [&str; 6] = [
    "harbor-api",
    "harbor-db",
    "quay-worker",
    "HBR-101",
    "sig:fsync-stall",
    "gen-asset-1",
];

/// Every KB input file under the root, relative and sorted.
pub fn files(root: &Path) -> TestResult<Vec<String>> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if entry.file_type()?.is_dir() {
                pending.push(path);
            } else if let Ok(relative) = path.strip_prefix(root) {
                let text = relative.to_string_lossy().into_owned();
                if text.ends_with(".md") || text.ends_with(".json") {
                    found.push(text);
                }
            }
        }
    }
    found.sort();
    Ok(found)
}

pub fn write(root: &Path, path: &str, text: &str) -> TestResult {
    let full = root.join(path);
    std::fs::create_dir_all(full.parent().ok_or("parent")?)?;
    std::fs::write(full, text)?;
    Ok(())
}

pub fn ticket(n: usize, mention: &str, status: &str) -> String {
    format!(
        "---\nticket: GEN-{n}\ntitle: Generated {n}\nassets: [{mention}]\nstatus: {status}\n---\n\n# GEN-{n}\n\nSee {mention}.\n"
    )
}

pub fn asset(n: usize, alias: &str) -> String {
    format!(
        "{{\"id\": \"gen-asset-{n}\", \"kind\": \"service\", \"name\": \"Gen {n}\", \"aliases\": [\"{alias}\"], \"projects\": [\"harbor\"]}}\n"
    )
}

/// One random step; returns its name.
pub fn step(w: &World, rng: &mut Rng, n: usize) -> TestResult<&'static str> {
    let mention = NAMES[rng.below(NAMES.len())];
    match rng.below(10) {
        choice @ 0..=2 => create(&w.kb, choice, n, mention),
        choice @ 3..=7 => change(&w.kb, rng, choice, n, mention),
        8 => {
            git(&w.kb, &["add", "-A"])?;
            if rng.below(3) == 0 {
                return Ok("stage");
            }
            let message = format!("step {n}");
            git(&w.kb, &["commit", "-qm", &message, "--allow-empty"])?;
            Ok("commit")
        }
        _ => {
            let commits = git(&w.kb, &["rev-list", "--count", "HEAD"])?;
            if commits.trim() == "1" || rng.below(2) == 1 {
                return Ok("leave dirty");
            }
            git(&w.kb, &["reset", "-q", "--hard", "HEAD~1"])?;
            git(&w.kb, &["clean", "-qfd"])?;
            Ok("reset")
        }
    }
}

/// A new ticket record, asset or plain document.
fn create(kb: &Path, choice: usize, n: usize, mention: &str) -> TestResult<&'static str> {
    Ok(match choice {
        0 => {
            let path = format!("ktlo/2026/gen-{n}-x.md");
            write(kb, &path, &ticket(n, mention, "todo"))?;
            "create ticket"
        }
        1 => {
            let path = format!("inventory/assets/gen-asset-{n}.json");
            write(kb, &path, &asset(n, "gen-alias"))?;
            "create asset"
        }
        _ => {
            let body = format!("# Note {n}\n\nWe rely on {mention} and ev:harbor/flush-latency.\n");
            write(kb, &format!("notes/note-{n}.md"), &body)?;
            "create doc"
        }
    })
}

/// An edit, deletion, rename, alias change or duplicated ID.
fn change(
    kb: &Path,
    rng: &mut Rng,
    choice: usize,
    n: usize,
    mention: &str,
) -> TestResult<&'static str> {
    let existing = files(kb)?;
    let picked = rng.pick(&existing).cloned();
    Ok(match (choice, picked) {
        (3, Some(path)) => {
            let mut text = std::fs::read_to_string(kb.join(&path))?;
            if path.ends_with(".md") {
                text.push_str(&format!(
                    "\nEdited {n}, see {mention}. Überprüfung ΣΊΓΜΑ İstanbul ﬁle 日本語テキスト MiXeD\n"
                ));
            } else {
                text = text.replace("active", "deprecated");
            }
            std::fs::write(kb.join(&path), text)?;
            "edit"
        }
        (4, Some(path)) if n.is_multiple_of(2) => {
            std::fs::write(kb.join(&path), "")?;
            "empty"
        }
        (4, Some(path)) => {
            std::fs::remove_file(kb.join(&path))?;
            "delete"
        }
        (5, Some(path)) => {
            let (stem, extension) = path.rsplit_once('.').ok_or("extension")?;
            std::fs::rename(
                kb.join(&path),
                kb.join(format!("{stem}-moved-{n}.{extension}")),
            )?;
            "rename"
        }
        (6, _) => {
            let alias = ["gen-alias", "ledger", "hapi", "shared-1"][rng.below(4)];
            write(kb, "inventory/assets/gen-asset-1.json", &asset(1, alias))?;
            "alias change"
        }
        (7, _) => {
            let id = rng.below(3);
            write(
                kb,
                &format!("ktlo/2026/dup-{n}.md"),
                &ticket(id, mention, "done"),
            )?;
            let first = format!("ktlo/2026/gen-{id}-x.md");
            write(kb, &first, &ticket(id, "harbor-db", "todo"))?;
            "duplicate id"
        }
        _ => "no file to change",
    })
}

/// One step that moves what the key tables are made from: a file at a
/// lower path that claims another file's ID, a claimant removed, a
/// project directory with and without a README and with and without a
/// file that claims it, a README's heading, a later claimant of an
/// asset's ID with an alias of its own, the
/// state of the fixture's run, its manifest gone and back, and another
/// file that claims the run's ID from a lower path.
pub fn keyed(w: &World, rng: &mut Rng, n: usize) -> TestResult<&'static str> {
    let kb = &w.kb;
    let project = format!("pier{}", rng.below(2));
    Ok(match rng.below(15) {
        0 => {
            let id = rng.below(3);
            write(
                kb,
                &format!("ktlo/2026/a-first-{n}.md"),
                &ticket(id, "harbor-db", "done"),
            )?;
            "a lower path claims an id"
        }
        1 => {
            let path = format!("ktlo/2026/gen-{}-x.md", rng.below(3));
            match std::fs::remove_file(kb.join(path)) {
                Ok(()) => "a claimant removed",
                Err(_) => "no claimant to remove",
            }
        }
        2 => {
            write(
                kb,
                &format!("{project}/notes-{n}.md"),
                &format!("# Notes {n}\n\nharbor-api\n"),
            )?;
            "a file in a project"
        }
        3 => {
            write(
                kb,
                &format!("{project}/README.md"),
                &format!("# Pier, as of {n}\n\nA project.\n"),
            )?;
            "a readme"
        }
        4 => match std::fs::remove_file(kb.join(format!("{project}/README.md"))) {
            Ok(()) => "a readme removed",
            Err(_) => "no readme to remove",
        },
        5 => {
            write(kb, &format!("{project}/a-{n}.md"), "No heading here.\n")?;
            "a first file in a project"
        }
        6 => {
            write(
                kb,
                "lantern/README.md",
                &format!("# Lantern, as of {n}\n\nA beacon.\n"),
            )?;
            "a readme's heading"
        }
        choice @ 7..=10 => run(kb, rng, choice)?,
        choice => claimed(kb, rng, choice, &project)?,
    })
}

/// The steps of the fixture's run: its state, its manifest gone and
/// back, another file that claims its ID from a lower path, that file
/// removed.
fn run(kb: &Path, rng: &mut Rng, choice: usize) -> TestResult<&'static str> {
    const RUN: &str = "runs/run-20261101T090000Z-a1b2c3/manifest.json";
    let manifest = |state: &str| {
        format!(
            "{{\n  \"run_id\": \"run-20261101T090000Z-a1b2c3\",\n  \"task\": \"Batch ledger writes rollout\",\n  \"project\": \"harbor\",\n  \"mode\": \"authoring\",\n  \"created\": \"2026-11-01T09:00:00Z\",\n  \"state\": \"{state}\"\n}}\n"
        )
    };
    Ok(match choice {
        7 => {
            write(
                kb,
                RUN,
                &manifest(["open", "closed", "abandoned"][rng.below(3)]),
            )?;
            "the run's state"
        }
        8 => match std::fs::remove_file(kb.join(RUN)) {
            Ok(()) => "the run's manifest removed",
            Err(_) => {
                write(kb, RUN, &manifest("open"))?;
                "the run's manifest back"
            }
        },
        9 => {
            write(kb, "runs/a-first/manifest.json", &manifest("closed"))?;
            "a lower path claims the run"
        }
        _ => match std::fs::remove_dir_all(kb.join("runs/a-first")) {
            Ok(()) => "the lower claimant of the run removed",
            Err(_) => "no lower claimant of the run",
        },
    })
}

/// A project that a file claims without a title, that claim removed, a
/// later claimant of an asset's ID with an alias of its own, and that
/// claimant removed.
fn claimed(kb: &Path, rng: &mut Rng, choice: usize, project: &str) -> TestResult<&'static str> {
    Ok(match choice {
        11 => {
            let status = "---\nphase: build\nowner: team-quay\n---\n\nNo heading here.\n";
            write(kb, &format!("{project}/STATUS.md"), status)?;
            "a project claimed without a title"
        }
        12 => match std::fs::remove_file(kb.join(format!("{project}/STATUS.md"))) {
            Ok(()) => "a project's claim removed",
            Err(_) => "no project's claim to remove",
        },
        13 => {
            let alias = ["dup-only", "ledger"][rng.below(2)];
            write(kb, "inventory/assets/zz-second-1.json", &asset(1, alias))?;
            "a later claimant with an alias of its own"
        }
        _ => match std::fs::remove_file(kb.join("inventory/assets/zz-second-1.json")) {
            Ok(()) => "the later claimant removed",
            Err(_) => "no later claimant to remove",
        },
    })
}

//! The operator's remembered project work trees (#952):
//! `$XDG_STATE_HOME/writfold/projects` (else `~/.local/state/writfold/projects`),
//! mode `0600` in a `0700` directory.
//!
//! Each line holds `<unix_secs>\t<path>` and NOTHING else (no prompt, no key,
//! no session content). At most [`MAX_PROJECTS`] entries are kept, newest first.
//! `[start] remember = false` in the operator's `harness.toml` disables writing.
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use writfold_harness_view::scene::wrong::ProjectRow;

/// Most project work trees retained in the state file (#952).
pub const MAX_PROJECTS: usize = 50;

/// Time budget for probing all project entries on the start screen so a slow
/// or hanging mount never stalls the screen (#952).
const PROBE_BUDGET: Duration = Duration::from_millis(1200);

/// One persisted entry: timestamp (Unix seconds) and absolute path.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub seen_unix: i64,
    pub path: PathBuf,
}

/// Resolve `$XDG_STATE_HOME/writfold` (when set and absolute), else
/// `<home>/.local/state/writfold`.
pub fn state_dir(home: &Path, xdg_state: Option<&Path>) -> PathBuf {
    match xdg_state.filter(|p| p.is_absolute()) {
        Some(dir) => dir.join("writfold"),
        None => home.join(".local").join("state").join("writfold"),
    }
}

/// Resolve the state directory for this process.
pub fn state_dir_here(home: &Path) -> PathBuf {
    let xdg = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from);
    state_dir(home, xdg.as_deref())
}

/// Path of the projects file inside `dir`.
pub fn file_path(dir: &Path) -> PathBuf {
    dir.join("projects")
}

/// Load entries newest-first. Returns `Err(reason)` when the file exists but
/// cannot be read or is damaged (never panics).
pub fn load(dir: &Path) -> Result<Vec<Entry>, String> {
    let file = file_path(dir);
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("could not read {}: {e}", file.display())),
    };
    let mut entries = Vec::new();
    let mut damaged = 0usize;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let Some((ts_str, path_str)) = line.split_once('\t') else {
            damaged += 1;
            continue;
        };
        let Ok(seen_unix) = ts_str.parse::<i64>() else {
            damaged += 1;
            continue;
        };
        if path_str.is_empty() || path_str.contains(['\0', '\n', '\r']) {
            damaged += 1;
            continue;
        }
        entries.push(Entry {
            seen_unix,
            path: PathBuf::from(path_str),
        });
    }
    if entries.is_empty() && damaged > 0 {
        return Err(format!(
            "{} is damaged ({damaged} unreadable line(s))",
            file.display()
        ));
    }
    entries.sort_by_key(|a| std::cmp::Reverse(a.seen_unix));
    entries.truncate(MAX_PROJECTS);
    Ok(entries)
}

/// Record `tree` as the newest project entry when `remember` is true and
/// `tree` is not itself refused by `start::tree`.
pub fn record(
    dir: &Path,
    tree: &Path,
    home: &Path,
    now_unix: i64,
    remember: bool,
) -> Result<(), String> {
    if !remember || super::tree(tree, home).is_err() {
        return Ok(());
    }
    let canon = std::fs::canonicalize(tree).unwrap_or_else(|_| tree.to_path_buf());
    let mut entries = load(dir).unwrap_or_default();
    entries.retain(|e| {
        let existing = std::fs::canonicalize(&e.path).unwrap_or_else(|_| e.path.clone());
        existing != canon
    });
    entries.insert(
        0,
        Entry {
            seen_unix: now_unix,
            path: canon,
        },
    );
    entries.truncate(MAX_PROJECTS);
    write_entries(dir, &entries)
}

fn write_entries(dir: &Path, entries: &[Entry]) -> Result<(), String> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut buf = String::new();
    for e in entries {
        buf.push_str(&format!("{}\t{}\n", e.seen_unix, e.path.display()));
    }
    let file = file_path(dir);
    writfold_runtime::fs::replace(&file, buf.as_bytes(), writfold_runtime::fs::Keep::Secret)
        .map_err(|e| format!("{}: {e}", file.display()))
}

/// One resolved row for the wrong-folder screen, pairing display row with its path.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ListedProject {
    pub path: PathBuf,
    pub row: ProjectRow,
}

/// Probe persisted entries into display rows within [`PROBE_BUDGET`] so a slow
/// or hanging filesystem never blocks the refusal screen (#952).
pub fn describe(
    entries: &[Entry],
    home: &Path,
    probe_branch: impl Fn(&Path) -> Option<String>,
    probe_last: impl Fn(&Path) -> Option<(String, Option<String>)>,
) -> Vec<ListedProject> {
    describe_within(entries, home, PROBE_BUDGET, probe_branch, probe_last)
}

pub fn describe_within(
    entries: &[Entry],
    home: &Path,
    budget: Duration,
    probe_branch: impl Fn(&Path) -> Option<String>,
    probe_last: impl Fn(&Path) -> Option<(String, Option<String>)>,
) -> Vec<ListedProject> {
    let started = Instant::now();
    let mut out = Vec::with_capacity(entries.len());
    for entry in entries {
        let shown = shorten(&entry.path, home);
        if super::tree(&entry.path, home).is_err() {
            out.push(ListedProject {
                path: entry.path.clone(),
                row: ProjectRow {
                    folder: shown,
                    off_reason: Some("refused as work tree".to_owned()),
                    ..ProjectRow::default()
                },
            });
            continue;
        }
        if started.elapsed() >= budget {
            out.push(ListedProject {
                path: entry.path.clone(),
                row: ProjectRow {
                    folder: shown,
                    branch: Some("not probed (time limit)".to_owned()),
                    date: Some(format_date(entry.seen_unix)),
                    prompt: None,
                    off_reason: None,
                },
            });
            continue;
        }
        if !entry.path.is_dir() {
            out.push(ListedProject {
                path: entry.path.clone(),
                row: ProjectRow {
                    folder: shown,
                    off_reason: Some("the folder is gone".to_owned()),
                    ..ProjectRow::default()
                },
            });
            continue;
        }
        let branch = probe_branch(&entry.path).or_else(|| Some("not a repository".to_owned()));
        let (date, prompt) = probe_last(&entry.path)
            .map(|(d, p)| (Some(d), p))
            .unwrap_or_else(|| (Some(format_date(entry.seen_unix)), None));
        out.push(ListedProject {
            path: entry.path.clone(),
            row: ProjectRow {
                folder: shown,
                branch,
                date,
                prompt,
                off_reason: None,
            },
        });
    }
    out
}

/// Complete a typed path prefix into matching subdirectories (#952).
pub fn complete_path(input: &str, home: &Path) -> Vec<ListedProject> {
    let expanded = expand_input(input, home);
    let (parent, prefix) = if input.ends_with('/') {
        (expanded.as_path(), "")
    } else {
        let p = expanded.parent().unwrap_or_else(|| Path::new("/"));
        let name = expanded.file_name().and_then(|n| n.to_str()).unwrap_or("");
        (p, name)
    };
    let Ok(read) = std::fs::read_dir(parent) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .filter(|p| {
            let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
                return false;
            };
            if !prefix.starts_with('.') && name.starts_with('.') {
                return false;
            }
            name.starts_with(prefix)
        })
        .collect();
    dirs.sort();
    dirs.truncate(20);
    dirs.into_iter()
        .map(|dir| {
            let shown = format!("{}/", shorten(&dir, home).trim_end_matches('/'));
            if super::tree(&dir, home).is_err() {
                return ListedProject {
                    path: dir,
                    row: ProjectRow {
                        folder: shown,
                        off_reason: Some("refused as work tree".to_owned()),
                        ..ProjectRow::default()
                    },
                };
            }
            let status = match super::branch(&dir) {
                Some(b) => format!("a repository · {b}"),
                None => "not a repository".to_owned(),
            };
            ListedProject {
                path: dir,
                row: ProjectRow {
                    folder: shown,
                    branch: Some(status),
                    date: None,
                    prompt: None,
                    off_reason: None,
                },
            }
        })
        .collect()
}

/// Expand leading `~` or `~/` to `home`.
pub fn expand_input(input: &str, home: &Path) -> PathBuf {
    if input == "~" {
        return home.to_path_buf();
    }
    if let Some(rest) = input.strip_prefix("~/") {
        return home.join(rest);
    }
    PathBuf::from(input)
}

/// Whether `input` should switch the refusal screen into path-completion mode.
pub fn looks_like_path(input: &str) -> bool {
    input.starts_with('/') || input.starts_with("~/") || input == "~" || input.starts_with("./")
}

/// Shorten `path` with `~` when under `home`.
pub fn shorten(path: &Path, home: &Path) -> String {
    if path == home {
        return "~".to_owned();
    }
    if let Ok(rel) = path.strip_prefix(home) {
        return format!("~/{}", rel.display());
    }
    path.display().to_string()
}

/// Format Unix timestamp as `DD Mon HH:MM` UTC (pure integer math).
pub fn format_date(unix_secs: i64) -> String {
    let secs = unix_secs.max(0);
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let (_, month, day) = civil_from_days(days);
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mon = MONTHS
        .get(month.saturating_sub(1) as usize)
        .unwrap_or(&"Jan");
    format!("{day:02} {mon} {hour:02}:{min:02}")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = y + i64::from(m <= 2);
    (y, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use writfold_runtime::testdir::Dir;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// Sentinel test (#952): the projects file holds paths and times ONLY
    /// (mode 0600 in 0700 dir), and is not written when `remember = false`.
    #[test]
    fn sentinel_file_holds_only_paths_and_times_and_honours_remember_false() -> TestResult {
        let dir = Dir::new("projects-sentinel")?;
        let home = dir.join("home");
        let proj = home.join("work/harbor");
        let state = dir.join("state/writfold");
        std::fs::create_dir_all(&proj)?;
        // remember = false writes nothing at all.
        record(&state, &proj, &home, 1_766_325_720, false)?;
        assert!(!file_path(&state).exists());
        // remember = true writes mode 0600 file in 0700 dir with only timestamp + path.
        record(&state, &proj, &home, 1_766_325_720, true)?;
        let file = file_path(&state);
        assert!(file.exists());
        let dir_mode = std::fs::metadata(&state)?.permissions().mode() & 0o777;
        let file_mode = std::fs::metadata(&file)?.permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700);
        assert_eq!(file_mode, 0o600);
        let text = std::fs::read_to_string(&file)?;
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 1);
        let (ts, path) = lines[0].split_once('\t').ok_or("no tab")?;
        assert_eq!(ts, "1766325720");
        assert!(path.ends_with("work/harbor"), "{path}");
        // Refused paths (home, root) are never recorded.
        record(&state, &home, &home, 1_766_325_730, true)?;
        record(&state, Path::new("/"), &home, 1_766_325_740, true)?;
        assert_eq!(load(&state)?.len(), 1);
        Ok(())
    }

    #[test]
    fn cap_at_50_entries_drops_oldest() -> TestResult {
        let dir = Dir::new("projects-cap")?;
        let home = dir.join("home");
        let state = dir.join("state");
        for i in 0..55_i64 {
            let p = home.join(format!("p-{i:02}"));
            std::fs::create_dir_all(&p)?;
            record(&state, &p, &home, 1_000 + i, true)?;
        }
        let entries = load(&state)?;
        assert_eq!(entries.len(), MAX_PROJECTS);
        assert_eq!(entries[0].seen_unix, 1_054);
        assert_eq!(entries[MAX_PROJECTS - 1].seen_unix, 1_005);
        Ok(())
    }

    /// Fault tests (#952): damaged/unreadable projects file never crashes, and
    /// a hanging probe stops at the time limit.
    #[test]
    fn fault_damaged_file_and_hanging_mount_respect_bounds() -> TestResult {
        let dir = Dir::new("projects-fault")?;
        let state = dir.join("state");
        std::fs::create_dir_all(&state)?;
        std::fs::write(file_path(&state), "not-a-number\t/x\ngarbage-line\n")?;
        let err = load(&state).err().ok_or("expected damaged error")?;
        assert!(err.contains("damaged"), "{err}");

        let home = dir.join("home");
        let a = home.join("a");
        let b = home.join("b");
        std::fs::create_dir_all(&a)?;
        std::fs::create_dir_all(&b)?;
        let entries = vec![
            Entry {
                seen_unix: 100,
                path: a,
            },
            Entry {
                seen_unix: 90,
                path: b,
            },
            Entry {
                seen_unix: 80,
                path: home.clone(),
            },
            Entry {
                seen_unix: 70,
                path: PathBuf::from("/"),
            },
        ];
        // Zero-duration budget simulates a hanging mount after entry 0.
        let rows = describe_within(
            &entries,
            &home,
            Duration::from_millis(0),
            |_| Some("main".into()),
            |_| None,
        );
        assert_eq!(rows.len(), 4);
        assert_eq!(
            rows[0].row.branch.as_deref(),
            Some("not probed (time limit)")
        );
        // Home and root rows are always marked off (refused), never selectable.
        assert!(rows[2].row.off_reason.is_some());
        assert!(rows[3].row.off_reason.is_some());
        Ok(())
    }
}

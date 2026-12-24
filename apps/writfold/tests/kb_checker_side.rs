//! #1222: the checkers of `kb stale` side by side. Three kinds, each with a
//! fake checker whose behaviour a variable sets: the answer does not depend
//! on the order in which they finish, one that hangs, dies or writes half an
//! answer leaves its own tokens unverifiable and the others as they were,
//! the bound for the whole holds, and no process is left behind.
mod checker;
mod own_home;

use checker::{Result, git, kb, put, world};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

const KINDS: [&str; 3] = ["one", "two", "three"];

/// `$MODE_<kind>` says what the checker does; `$MEET` is a folder where
/// each waits for all three, so they answer only when run side by side.
const FAKE: &str = r#"#!/bin/sh
kind=${0##*-}
eval "mode=\${MODE_$kind:-0}"
if [ -n "${MEET:-}" ]; then
  : > "$MEET/$kind"
  tries=0
  while [ "$(ls "$MEET" | wc -l)" -lt 3 ]; do
    tries=$((tries + 1)); [ "$tries" -lt 600 ] || exit 1
    sleep 0.05
  done
fi
echo "{\"v\":1,\"name\":\"$kind\",\"version\":\"1\",\"kinds\":[\"$kind\"],\"ops\":[\"check\"],\"token_versions\":[1]}"
case "$mode" in
hang) sleep 600 & echo $! > "$PIDS/$kind"; wait ;;
die) sleep 600 & echo $! > "$PIDS/$kind"; kill -9 $$ ;;
partial) printf '{"v":1,"id":"'; exit 0 ;;
partial-hang) printf '{"v":1,"id":"'; sleep 600 & echo $! > "$PIDS/$kind"; wait ;;
*) sleep "$mode" ;;
esac
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":"\([^"]*\)".*/\1/p')
  case "$line" in
  *'"op":"check"'*)
    case "$line" in *old*) said=gone ;; *) said=fresh ;; esac
    echo "{\"v\":1,\"id\":\"$id\",\"status\":\"$said\",\"at\":\"r1\"}" ;;
  esac
done
"#;

/// A checker that three kinds name; it fails when it runs beside itself.
const SHARED: &str = r#"#!/bin/sh
mkdir "$LOCK" || exit 1
sleep 0.3
echo '{"v":1,"name":"one","version":"1","kinds":["one","two","three"],"ops":["check"],"token_versions":[1]}'
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":"\([^"]*\)".*/\1/p')
  case "$line" in
  *'"op":"check"'*) echo "{\"v\":1,\"id\":\"$id\",\"status\":\"fresh\"}" ;;
  esac
done
rmdir "$LOCK"
"#;

/// The output row for the token at `path=`, of whichever kind.
fn row<'a>(text: &'a str, path: &str) -> &'a str {
    let found = format!(":{path} ");
    text.lines()
        .find(|l| l.starts_with("cite ") && l.contains(&found))
        .unwrap_or("")
}

struct World {
    root: checker::Root,
}

fn kind_file(kind: &str, checker: &str) -> String {
    format!(
        "schema = \"writfold-source/1\"\nkind = \"{kind}\"\nfreshness = \"checked\"\nchecker = \"{checker}\"\nfields = [\"path\"]\nrequired = [\"path\"]\n"
    )
}

/// Three checked kinds, each with a token that is fresh and one that is gone.
fn three(name: &str) -> Result<World> {
    let tokens: Vec<String> = KINDS
        .iter()
        .flat_map(|k| ["new", "old"].map(|which| format!("⟦cite kind={k} path=lib/{k}-{which}.c⟧")))
        .collect();
    let tokens: Vec<&str> = tokens.iter().map(String::as_str).collect();
    let root = world(name, &tokens, false)?;
    for kind in KINDS {
        put(
            &root.kb().join(format!(".writfold/sources/{kind}.toml")),
            &kind_file(kind, kind),
        )?;
        let file = root.bin().join(format!("writfold-check-{kind}"));
        fs::write(&file, FAKE)?;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
    }
    fs::create_dir_all(root.0.join("pids"))?;
    git(&root.kb(), &["add", "-A"])?;
    git(&root.kb(), &["commit", "-q", "-m", "kinds"])?;
    Ok(World { root })
}

impl World {
    /// `kb stale` with the checkers told what to do: the answer without the
    /// timing notes and the index's state, and the timing notes.
    fn stale(&self, args: &[&str], env: &[(&str, &str)]) -> Result<(String, Vec<String>)> {
        let pids = self.root.0.join("pids").display().to_string();
        let mut all = vec![("PIDS", pids.as_str())];
        all.extend_from_slice(env);
        let mut words = vec!["stale"];
        words.extend_from_slice(args);
        let (text, _) = kb(&self.root, &words, &all)?;
        let (notes, rest): (Vec<&str>, Vec<&str>) = text
            .lines()
            .partition(|l| l.starts_with("# note: checker "));
        let rest: Vec<String> = rest
            .iter()
            .map(|l| {
                (l.split(' '))
                    .filter(|w| !w.starts_with("index="))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        let notes = notes.into_iter().map(str::to_owned).collect();
        Ok((rest.join("\n"), notes))
    }

    /// Nothing a checker started is still there, running or unreaped.
    fn left_nothing(&self) -> Result {
        for entry in fs::read_dir(self.root.0.join("pids"))? {
            let pid = fs::read_to_string(entry?.path())?;
            let stat = std::path::Path::new("/proc").join(pid.trim()).join("stat");
            assert!(!stat.exists(), "the checker's child {pid} outlived it");
        }
        Ok(())
    }
}

/// (kind, how it ended) of each timing note.
fn ended(notes: &[String]) -> Vec<(String, String)> {
    notes
        .iter()
        .map(|n| {
            let kind = n.split("(kind ").nth(1).and_then(|r| r.split(')').next());
            let how = n.rsplit(' ').next().unwrap_or_default();
            (kind.unwrap_or_default().to_owned(), how.to_owned())
        })
        .collect()
}

fn all_ended(how: [&str; 3]) -> Vec<(String, String)> {
    ["one", "three", "two"]
        .into_iter()
        .zip(how)
        .map(|(k, h)| (k.to_owned(), h.to_owned()))
        .collect()
}

#[test]
fn they_run_side_by_side() -> Result {
    let w = three("side-meet")?;
    let meet = w.root.0.join("meet");
    fs::create_dir_all(&meet)?;
    let meet = meet.display().to_string();
    let (text, notes) = w.stale(&[], &[("MEET", meet.as_str())])?;
    assert!(text.contains("checked=6 stale=3 unverifiable=0"), "{text}");
    assert_eq!(ended(&notes), all_ended(["answered"; 3]));
    assert!(
        notes.iter().all(|n| n.contains("2 tokens asked")),
        "{notes:?}"
    );
    Ok(())
}

#[test]
fn the_answer_does_not_depend_on_the_order_of_the_answers() -> Result {
    let w = three("side-order")?;
    let sleeps = ["0", "0.2", "0.4"];
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let (one_by_one, notes) = w.stale(&[], &[("WRITFOLD_STALE_JOBS", "1")])?;
    assert_eq!(ended(&notes), all_ended(["answered"; 3]));
    for order in orders {
        let env: Vec<(String, &str)> = (KINDS.iter().zip(order))
            .map(|(k, i)| (format!("MODE_{k}"), sleeps[i]))
            .collect();
        let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        let (text, notes) = w.stale(&[], &env)?;
        assert_eq!(text, one_by_one, "{order:?}");
        assert_eq!(ended(&notes), all_ended(["answered"; 3]));
    }
    Ok(())
}

#[test]
fn a_checker_that_hangs_dies_or_stops_halfway_fails_its_own_tokens_only() -> Result {
    let cases = [
        ("hang", "timed out after 2 s", "timeout"),
        ("die", "killed by signal 9", "failed"),
        ("partial", "a line that is not a JSON object", "failed"),
        ("partial-hang", "timed out after 2 s", "timeout"),
    ];
    for (mode, why, how) in cases {
        let w = three(&format!("side-{mode}"))?;
        let env = [("MODE_two", mode), ("WRITFOLD_CHECKER_TIMEOUT", "2")];
        let started = Instant::now();
        let (text, notes) = w.stale(&[], &env)?;
        assert!(started.elapsed() < Duration::from_secs(60), "{mode}");
        assert!(
            text.contains("checked=6 stale=2 unverifiable=2"),
            "{mode}\n{text}"
        );
        for path in ["lib/two-new.c", "lib/two-old.c"] {
            let found = row(&text, path);
            assert!(
                found.contains("checker-failed (two)") && found.contains(why),
                "{mode}: {found}"
            );
        }
        assert_eq!(ended(&notes), all_ended(["answered", "answered", how]));
        w.left_nothing()?;
        // The others' verdicts are saved; the failed kind's read as failed
        // there too, never fresh.
        let (cached, _) = w.stale(&["--cached"], &[])?;
        assert!(row(&cached, "lib/one-old.c").contains("[gone]"), "{cached}");
        assert!(
            row(&cached, "lib/two-new.c").contains("[unverifiable]"),
            "{mode}\n{cached}"
        );
        assert!(
            cached.contains("checked=6 stale=2 unverifiable=2"),
            "{mode}\n{cached}"
        );
    }
    Ok(())
}

#[test]
fn two_cut_at_one_deadline_leave_nothing() -> Result {
    let w = three("side-both-hang")?;
    let env = [
        ("MODE_one", "hang"),
        ("MODE_two", "hang"),
        ("WRITFOLD_CHECKER_TIMEOUT", "2"),
    ];
    let (text, notes) = w.stale(&[], &env)?;
    assert!(text.contains("checked=6 stale=1 unverifiable=4"), "{text}");
    assert_eq!(ended(&notes), all_ended(["timeout", "answered", "timeout"]));
    assert_eq!(fs::read_dir(w.root.0.join("pids"))?.count(), 2);
    w.left_nothing()
}

#[test]
fn one_checker_of_two_kinds_never_runs_twice_at_once() -> Result {
    let w = three("side-same")?;
    for kind in ["two", "three"] {
        put(
            &w.root.kb().join(format!(".writfold/sources/{kind}.toml")),
            &kind_file(kind, "one"),
        )?;
    }
    fs::write(w.root.bin().join("writfold-check-one"), SHARED)?;
    git(&w.root.kb(), &["commit", "-qam", "one checker"])?;
    let lock = w.root.0.join("lock").display().to_string();
    let (text, notes) = w.stale(&[], &[("LOCK", lock.as_str())])?;
    assert!(text.contains("checked=6 stale=0 unverifiable=0"), "{text}");
    assert_eq!(ended(&notes), all_ended(["answered"; 3]));
    Ok(())
}

#[test]
fn the_bound_for_the_whole_is_not_a_product_of_the_deadlines() -> Result {
    let w = three("side-total")?;
    // One at a time: `one` hangs and takes all of the 3 s; the two after it
    // are not started, though each would have had 60 s of its own.
    let env = [
        ("MODE_one", "hang"),
        ("WRITFOLD_STALE_JOBS", "1"),
        ("WRITFOLD_CHECKER_TOTAL_TIMEOUT", "3"),
    ];
    let started = Instant::now();
    let (text, notes) = w.stale(&[], &env)?;
    assert!(
        started.elapsed() < Duration::from_secs(40),
        "{:?}",
        started.elapsed()
    );
    assert!(text.contains("checked=6 stale=0 unverifiable=6"), "{text}");
    for path in ["lib/one-new.c", "lib/three-old.c", "lib/two-new.c"] {
        assert!(
            row(&text, path).contains("timed out: the 3 s for all checkers ran out"),
            "{text}"
        );
    }
    assert_eq!(ended(&notes), all_ended(["timeout"; 3]));
    w.left_nothing()
}

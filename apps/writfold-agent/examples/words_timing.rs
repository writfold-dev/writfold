//! Timing and count probe over the shipped byte matcher (`writfold-harness-view::rank`,
//! #1688): measures T1–T3 and verifies K1–K4 on 100,000 synthetic paths, 500
//! names, and an optional real tree file list (`--paths FILE`).
//!
//!     cargo run --release --offline -p writfold-agent --example words_timing -- [--paths FILE] [--json]
use std::collections::BTreeSet;
use std::time::Instant;
use writfold_harness_view::rank::{
    INPUT_MATCH_CAP, MAX_PASSES_PER_CANDIDATE, Matcher, SLICE_SIZE, Source, Store,
    rank_fields_counted,
};

struct Row {
    letters: String,
    matched: usize,
    fresh_ms: f64,
    narrow_ms: f64,
    read: usize,
    examined: usize,
    prev_matched: usize,
    max_passes: usize,
    allocs: u64,
}

fn synthetic_paths(count: usize) -> Vec<String> {
    let mut seed = 0x5eed_u64;
    let mut next = |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).unwrap_or(0) % below.max(1)
    };
    let letters = b"etaoinsrhldcumfpgwybvk";
    let mut words: Vec<String> = [
        "src", "main", "lib", "core", "index", "kb", "test", "mod", "view", "agent",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    while words.len() < 400 {
        let len = 3 + next(7);
        let word: String = (0..len)
            .filter_map(|_| letters.get(next(letters.len())).map(|&b| b as char))
            .collect();
        words.push(word);
    }
    let endings = ["rs", "md", "toml", "lean", "tla", "py", "json", "txt"];
    let mut out = Vec::with_capacity(count);
    while out.len() < count {
        let mut path = String::new();
        for _ in 0..2 + next(5) {
            if let Some(w) = words.get(next(words.len())) {
                path.push_str(w);
            }
            path.push('/');
        }
        if let Some(w) = words.get(next(words.len())) {
            path.push_str(w);
        }
        if next(3) == 0 {
            path.push('_');
            if let Some(w) = words.get(next(words.len())) {
                path.push_str(w);
            }
        }
        path.push('.');
        if let Some(e) = endings.get(next(endings.len())) {
            path.push_str(e);
        }
        out.push(path);
    }
    out
}

fn ms(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

fn median(values: &[f64]) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    sorted.get(mid).copied().unwrap_or(0.0)
}

fn measure_paths(paths: &[String], words: &[&str]) -> (f64, Vec<Row>) {
    let began = Instant::now();
    let store = Store::of(paths);
    let ingest_ms = ms(began);
    let mut matcher = Matcher::new();
    matcher.prepare(&store);
    let mut rows = Vec::new();
    for &word in words {
        let mut prev_matched = store.len();
        for end in 1..=word.len() {
            let Some(letters) = word.get(..end) else {
                continue;
            };
            let mut fresh_ms = f64::MAX;
            for _ in 0..5 {
                matcher.clear_state();
                let t = Instant::now();
                matcher.key(&store, letters, false, true);
                fresh_ms = fresh_ms.min(ms(t));
            }
            let mut narrow_ms = f64::MAX;
            let mut stats = writfold_harness_view::rank::Stats::default();
            let mut allocs = 0_u64;
            for _ in 0..5 {
                matcher.clear_state();
                if end > 1
                    && let Some(prev) = word.get(..end.saturating_sub(1))
                {
                    prev_matched = matcher.key(&store, prev, false, true);
                } else {
                    prev_matched = store.len();
                }
                let t = Instant::now();
                let counted = allocation_counter::measure(|| {
                    matcher.key(&store, letters, false, true);
                });
                narrow_ms = narrow_ms.min(ms(t));
                stats = matcher.stats();
                allocs = allocs.max(counted.count_total);
            }
            rows.push(Row {
                letters: letters.to_owned(),
                matched: stats.matched,
                fresh_ms,
                narrow_ms,
                read: stats.read,
                examined: stats.examined,
                prev_matched,
                max_passes: stats.max_passes,
                allocs,
            });
        }
    }
    (ingest_ms, rows)
}

fn measure_names() -> f64 {
    let names: Vec<String> = synthetic_paths(500)
        .into_iter()
        .map(|p| p.replace('/', "-"))
        .collect();
    let store = Store::of(&names);
    let mut matcher = Matcher::new();
    matcher.prepare(&store);
    let mut worst = 0.0_f64;
    for word in ["main", "kb", "view-test", "e"] {
        for end in 1..=word.len() {
            let Some(letters) = word.get(..end) else {
                continue;
            };
            matcher.clear_state();
            let t = Instant::now();
            matcher.key(&store, letters, true, true);
            worst = worst.max(ms(t));
        }
    }
    worst
}

fn print_table(label: &str, count: usize, bytes: usize, ingest_ms: f64, rows: &[Row]) {
    println!("{label}: {count} paths, {bytes} bytes; ingested in {ingest_ms:.2} ms");
    println!(
        "{:<12} {:>7} {:>10} {:>10} {:>7} {:>7} {:>6}",
        "letters", "match", "every ms", "typed ms", "read", "passes", "allocs"
    );
    for r in rows {
        println!(
            "{:<12} {:>7} {:>10.2} {:>10.2} {:>7} {:>7} {:>6}",
            r.letters, r.matched, r.fresh_ms, r.narrow_ms, r.read, r.max_passes, r.allocs
        );
    }
}

fn json_summary(
    ingest_ms: f64,
    names_worst_ms: f64,
    rows: &[Row],
    real_ingest_ms: Option<f64>,
    real_count: usize,
) -> String {
    let narrow_times: Vec<f64> = rows.iter().map(|r| r.narrow_ms).collect();
    let t1_median_ms = median(&narrow_times);
    let k1_ok = rows
        .iter()
        .all(|r| r.letters.len() <= 1 || r.examined <= r.prev_matched);
    let k2_allocs: u64 = rows.iter().map(|r| r.allocs).max().unwrap_or(0);
    let k3_zzq_read = rows
        .iter()
        .find(|r| r.letters == "zzq")
        .map_or(0, |r| r.read);
    let k4_max_passes = rows.iter().map(|r| r.max_passes).max().unwrap_or(0);
    let skills: Vec<String> = (0..2_000).map(|i| format!("skill-{i:04}")).collect();
    let (_, _, k6_input) = rank_fields_counted(
        skills
            .iter()
            .enumerate()
            .map(|(o, s)| ([s.as_str()], o, s.as_str())),
        "sk",
        Source::Skills,
    );
    serde_json::json!({
        "counts": {
            "k1_narrowing_ok": k1_ok,
            "k2_max_key_allocations": k2_allocs,
            "k3_zzq_read": k3_zzq_read,
            "k4_max_passes": k4_max_passes,
            "k4_limit": MAX_PASSES_PER_CANDIDATE,
            "k5_slice_size": SLICE_SIZE,
            "k6_input_examined": k6_input,
            "k6_input_limit": INPUT_MATCH_CAP,
        },
        "times_ms": {
            "t1_median_ms": (t1_median_ms * 100.0).round() / 100.0,
            "t2_worst_ms": (names_worst_ms * 1000.0).round() / 1000.0,
            "t3_ingest_ms": (ingest_ms * 100.0).round() / 100.0,
            "real_tree_count": real_count,
            "real_tree_ingest_ms": real_ingest_ms.map(|v| (v * 100.0).round() / 100.0),
        }
    })
    .to_string()
}

fn load_real_paths(file: &str) -> Result<Vec<String>, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let set: BTreeSet<String> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    let mut out: Vec<String> = set.into_iter().collect();
    out.sort_by_key(String::len);
    Ok(out)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut real_file: Option<String> = None;
    let mut as_json = false;
    while let Some(arg) = args.next() {
        if arg == "--paths" {
            real_file = args.next();
        } else if arg == "--json" {
            as_json = true;
        }
    }
    let words = ["srcmain", "kbidx", "viewtest.rs", "zzq"];
    let synth = synthetic_paths(100_000);
    let synth_bytes: usize = synth.iter().map(String::len).sum();
    let (ingest_ms, synth_rows) = measure_paths(&synth, &words);
    let names_worst = measure_names();
    let real = real_file.as_deref().map(|file| {
        load_real_paths(file).unwrap_or_else(|err| {
            eprintln!("words_timing: {err}");
            std::process::exit(1);
        })
    });
    let real_measured = real.as_ref().map(|paths| {
        let bytes: usize = paths.iter().map(String::len).sum();
        let (ms_in, rows) = measure_paths(paths, &words);
        (paths.len(), bytes, ms_in, rows)
    });
    if as_json {
        let (real_ms, real_n) = real_measured
            .as_ref()
            .map_or((None, 0), |(n, _, ms_in, _)| (Some(*ms_in), *n));
        println!(
            "{}",
            json_summary(ingest_ms, names_worst, &synth_rows, real_ms, real_n)
        );
        return;
    }
    print_table(
        "synthetic-100k",
        synth.len(),
        synth_bytes,
        ingest_ms,
        &synth_rows,
    );
    println!("500 names (runs only): worst key {names_worst:.3} ms");
    if let Some((n, bytes, ms_in, rows)) = &real_measured {
        println!();
        print_table("real-tree", *n, *bytes, *ms_in, rows);
    }
}

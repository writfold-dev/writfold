//! Gate checks for K1–K6 (counts that fail the gate) and T1–T3 (times said
//! when late, refusing nothing), with one planted mistake per count (#1688).
use super::*;
use writfold_harness_view::rank::{
    self, INPUT_MATCH_CAP, MAX_PASSES_PER_CANDIDATE, Source, class_passes,
};

const T1_MARK_MS: f64 = 16.0;
const T2_MARK_MS: f64 = 1.0;
const T3_MARK_MS: f64 = 50.0;

#[derive(Clone, Copy, Debug, Default)]
struct CountReport {
    k1_extending_examined: usize,
    k1_prev_matched: usize,
    k2_key_allocations: u64,
    k3_unmatched_letter_read: usize,
    k4_max_passes: usize,
    k5_preempted_after: usize,
    k6_input_examined: usize,
    k6_publishes_in_one_frame: usize,
}

#[derive(Clone, Copy, Debug, Default)]
struct TimeReport {
    t1_median_ms: f64,
    t2_worst_ms: f64,
    t3_ingest_ms: f64,
}

fn judge_counts(r: &CountReport) -> Vec<String> {
    let mut bad = Vec::new();
    if r.k1_extending_examined > r.k1_prev_matched {
        bad.push(format!(
            "K1: extending key examined {} > {} prior matches",
            r.k1_extending_examined, r.k1_prev_matched
        ));
    }
    if r.k2_key_allocations > 0 {
        bad.push(format!("K2: key allocated {} times", r.k2_key_allocations));
    }
    if r.k3_unmatched_letter_read > 0 {
        bad.push(format!(
            "K3: read {} candidates lacking a typed letter",
            r.k3_unmatched_letter_read
        ));
    }
    if r.k4_max_passes > MAX_PASSES_PER_CANDIDATE {
        bad.push(format!(
            "K4: candidate read {} times (> {MAX_PASSES_PER_CANDIDATE})",
            r.k4_max_passes
        ));
    }
    if r.k5_preempted_after > SLICE_SIZE {
        bad.push(format!(
            "K5: names thread examined {} before checking newer letters (> {SLICE_SIZE})",
            r.k5_preempted_after
        ));
    }
    if r.k6_input_examined > INPUT_MATCH_CAP {
        bad.push(format!(
            "K6: input thread examined {} candidates (> {INPUT_MATCH_CAP})",
            r.k6_input_examined
        ));
    }
    if r.k6_publishes_in_one_frame > 1 {
        bad.push(format!(
            "K6: published {} times inside one 16 ms frame (> 1)",
            r.k6_publishes_in_one_frame
        ));
    }
    bad
}

fn judge_times(t: &TimeReport) -> Vec<String> {
    let mut slow = Vec::new();
    if t.t1_median_ms > T1_MARK_MS {
        slow.push(format!(
            "T1: median {:.2} ms past mark {T1_MARK_MS:.0} ms",
            t.t1_median_ms
        ));
    }
    if t.t2_worst_ms > T2_MARK_MS {
        slow.push(format!(
            "T2: worst {:.2} ms past mark {T2_MARK_MS:.0} ms",
            t.t2_worst_ms
        ));
    }
    if t.t3_ingest_ms > T3_MARK_MS {
        slow.push(format!(
            "T3: ingest {:.2} ms past mark {T3_MARK_MS:.0} ms",
            t.t3_ingest_ms
        ));
    }
    slow
}

fn verdict(slow: &[String], failures: &[String]) -> bool {
    let _ = slow;
    failures.is_empty()
}

/// Deterministic path generator matching `match_draft.rs` (contains no `z`/`q`).
fn synthetic_paths(count: usize) -> Vec<String> {
    let mut seed = 0x5eed_u64;
    let mut next = |below: usize| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) as usize) % below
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
            .map(|_| letters[next(letters.len())] as char)
            .collect();
        words.push(word);
    }
    let endings = ["rs", "md", "toml", "lean", "tla", "py", "json", "txt"];
    let mut out = Vec::with_capacity(count);
    while out.len() < count {
        let mut path = String::new();
        for _ in 0..2 + next(5) {
            path.push_str(&words[next(words.len())]);
            path.push('/');
        }
        path.push_str(&words[next(words.len())]);
        if next(3) == 0 {
            path.push('_');
            path.push_str(&words[next(words.len())]);
        }
        path.push('.');
        path.push_str(endings[next(endings.len())]);
        out.push(path);
    }
    out
}

fn measure_k5(store: &Store, slice_len: usize) -> (usize, bool, String) {
    let to = Queue::new(16);
    let (tx, mut rx) = mpsc::unbounded_channel();
    let mut held = Held::new(PathBuf::from("/nowhere"), to, tx.clone(), Duration::ZERO);
    held.store = store.clone();
    held.matcher.prepare(&held.store);
    let now = Instant::now();
    held.take(
        Ask::Rows {
            letters: "s".to_owned(),
            opened: false,
        },
        now,
    );
    // Run exactly one slice, then enqueue a newer key and poll between slices.
    held.step_slice(slice_len, now);
    let examined_before_check = held.matcher.stats().examined;
    drop(tx.send(Ask::Rows {
        letters: "zzq".to_owned(),
        opened: false,
    }));
    let alive = drain_queued(&mut held, &mut rx);
    (examined_before_check, alive, held.letters)
}

fn measure_k6_frame_publishes(frame_gap: Duration) -> (usize, Option<Found>) {
    let to = Queue::new(64);
    let rows = to.clone();
    let (tx, _rx) = mpsc::unbounded_channel();
    let files: BTreeSet<String> = (0..32).map(|i| format!("src/file_{i:02}.rs")).collect();
    let mut held = Held::new(PathBuf::from("/nowhere"), to, tx, frame_gap);
    held.store = Store::for_files(&files);
    held.matcher.prepare(&held.store);
    held.files = Arc::new(files);
    let t0 = Instant::now();
    for step in 0..10_u64 {
        let now = t0 + Duration::from_millis(step);
        let letters = format!("file_{}", step % 3);
        held.take(
            Ask::Rows {
                letters,
                opened: false,
            },
            now,
        );
        while held.matching {
            held.step_slice(SLICE_SIZE, now);
        }
    }
    let in_one_frame = held.published;
    held.flush_due(t0 + FRAME_INTERVAL);
    drop(held);
    let mut last = None;
    while rows.waiting() {
        if let Some(Input::File(Said::Rows(found))) = rows.recv() {
            last = Some(found);
        }
    }
    (in_one_frame, last)
}

fn measure_shipped_counts() -> (CountReport, bool, String, Option<String>) {
    let paths = synthetic_paths(20_000);
    let store = Store::of(&paths);
    let mut matcher = Matcher::new();
    matcher.prepare(&store);

    // K1 + K2 + K4 on incremental typing.
    let mut max_passes = 0_usize;
    let mut allocs = 0_u64;
    let mut prev_matched = store.len();
    let mut worst_k1 = (0_usize, 1_usize);
    for letters in ["s", "sr", "src", "srcm", "srcma", "srcmain"] {
        let measured = allocation_counter::measure(|| {
            matcher.key(&store, letters, false, true);
        });
        allocs = allocs.saturating_add(measured.count_total);
        let s = matcher.stats();
        max_passes = max_passes.max(s.max_passes);
        if (letters.len() > 1 && s.examined > prev_matched) || letters == "src" {
            worst_k1 = (s.examined, prev_matched);
        }
        prev_matched = s.matched;
    }

    // K3: unmatched letter skips all candidates unread via 8-byte bitmask.
    matcher.clear_state();
    let k3_allocs = allocation_counter::measure(|| {
        matcher.key(&store, "zzq", false, true);
    });
    allocs = allocs.saturating_add(k3_allocs.count_total);
    let k3_read = matcher.stats().read;

    // K5: names thread slices at 8,192 and checks for newer letters between slices.
    let (k5_preempted, k5_alive, k5_letters) = measure_k5(&store, SLICE_SIZE);

    // K6a: input thread caps matching at 1,024 candidates per key.
    let skills: Vec<String> = (0..2_500).map(|i| format!("skill-{i:04}")).collect();
    let (_, _, k6_input) = rank::rank_fields_counted(
        skills
            .iter()
            .enumerate()
            .map(|(order, s)| ([s.as_str()], order, s.as_str())),
        "sk",
        Source::Skills,
    );

    // K6b: rows published at most once per 16 ms frame, latest flushed after frame.
    let (k6_publishes, last) = measure_k6_frame_publishes(FRAME_INTERVAL);

    let report = CountReport {
        k1_extending_examined: worst_k1.0,
        k1_prev_matched: worst_k1.1,
        k2_key_allocations: allocs,
        k3_unmatched_letter_read: k3_read,
        k4_max_passes: max_passes,
        k5_preempted_after: k5_preempted,
        k6_input_examined: k6_input,
        k6_publishes_in_one_frame: k6_publishes,
    };
    (report, k5_alive, k5_letters, last.map(|f| f.letters))
}

#[test]
fn counts_k1_to_k6_hold_on_shipped_matcher_and_names_thread() {
    let (report, k5_alive, k5_letters, last_letters) = measure_shipped_counts();
    assert!(k5_alive);
    assert_eq!(k5_letters, "zzq");
    assert_eq!(last_letters.as_deref(), Some("file_0"));
    let failures = judge_counts(&report);
    assert!(failures.is_empty(), "{failures:#?}\nreport: {report:#?}");
    // Also verify all 7 classes + miss directly through `class_passes` <= 5.
    for (hay, needle) in [
        ("src/a", "a"),
        ("src/ab", "a"),
        ("src/ba", "a"),
        ("crates/a/z.rs", "crates/a"),
        ("vendor/crates/a/z.rs", "crates/a"),
        ("src/s_c_o_p.rs", "scop"),
        ("src/scene/opening.rs", "scop"),
        ("src/main.rs", "zzq"),
    ] {
        let name = rank::bytes::name_at(hay.as_bytes());
        for runs in [false, true] {
            let (_, passes) = class_passes(hay.as_bytes(), name, needle.as_bytes(), runs);
            assert!(
                passes <= MAX_PASSES_PER_CANDIDATE,
                "{hay} / {needle}: {passes}"
            );
        }
    }
}

#[test]
fn each_of_k1_to_k6_fails_the_gate_on_a_planted_mistake() {
    let (base, _, _, _) = measure_shipped_counts();
    assert!(judge_counts(&base).is_empty());

    // Planted K1: forget narrowing before extending "s" -> "sr".
    let paths = synthetic_paths(20_000);
    let store = Store::of(&paths);
    let mut matcher = Matcher::new();
    matcher.prepare(&store);
    let prev = matcher.key(&store, "s", false, true);
    matcher.clear_state(); // planted mistake: drops narrowed candidate set
    matcher.key(&store, "sr", false, true);
    let k1_bad = CountReport {
        k1_extending_examined: matcher.stats().examined,
        k1_prev_matched: prev,
        ..base
    };
    assert!(judge_counts(&k1_bad).iter().any(|m| m.starts_with("K1:")));

    // Planted K2: allocate during a key.
    let k2_alloc = allocation_counter::measure(|| {
        let extra = String::from("planted-key-alloc");
        std::hint::black_box(&extra);
        matcher.key(&store, "src", false, true);
    });
    let k2_bad = CountReport {
        k2_key_allocations: k2_alloc.count_total,
        ..base
    };
    assert!(judge_counts(&k2_bad).iter().any(|m| m.starts_with("K2:")));

    // Planted K3: bypass the 8-byte bitmask check on "zzq".
    let mut unmasked_read = 0_usize;
    for idx in 0..store.len() {
        let (hay, name) = store.get(idx as u32);
        unmasked_read += 1;
        let _ = class_passes(hay, name, b"zzq", false);
    }
    let k3_bad = CountReport {
        k3_unmatched_letter_read: unmasked_read,
        ..base
    };
    assert!(judge_counts(&k3_bad).iter().any(|m| m.starts_with("K3:")));

    // Planted K4: two extra redundant passes over a candidate (> 5).
    let (_, shipped_passes) = class_passes(b"vendor/crates/a/z.rs", 16, b"crates/a", false);
    let k4_bad = CountReport {
        k4_max_passes: shipped_passes + 2,
        ..base
    };
    assert!(judge_counts(&k4_bad).iter().any(|m| m.starts_with("K4:")));

    // Planted K5: unsliced matching (slice_len = usize::MAX) does not preempt.
    let (k5_unsliced, _, _) = measure_k5(&store, usize::MAX);
    let k5_bad = CountReport {
        k5_preempted_after: k5_unsliced,
        ..base
    };
    assert!(judge_counts(&k5_bad).iter().any(|m| m.starts_with("K5:")));

    // Planted K6a: input thread matches without the 1,024 cap.
    let skills: Vec<String> = (0..2_500).map(|i| format!("skill-{i:04}")).collect();
    let (_, _, uncapped) = rank::rank_fields_counted(
        skills
            .iter()
            .enumerate()
            .map(|(order, s)| ([s.as_str()], order, s.as_str())),
        "sk",
        Source::Files,
    );
    let k6a_bad = CountReport {
        k6_input_examined: uncapped,
        ..base
    };
    assert!(judge_counts(&k6a_bad).iter().any(|m| m.starts_with("K6:")));

    // Planted K6b: publish immediately with zero frame pacing.
    let (unpaced, _) = measure_k6_frame_publishes(Duration::ZERO);
    let k6b_bad = CountReport {
        k6_publishes_in_one_frame: unpaced,
        ..base
    };
    assert!(judge_counts(&k6b_bad).iter().any(|m| m.starts_with("K6:")));
}

#[test]
fn late_t1_to_t3_warn_without_failing_while_any_count_failure_fails() {
    let fast = TimeReport {
        t1_median_ms: 4.0,
        t2_worst_ms: 0.05,
        t3_ingest_ms: 9.0,
    };
    let slow = TimeReport {
        t1_median_ms: 25.0,
        t2_worst_ms: 2.5,
        t3_ingest_ms: 75.0,
    };
    assert!(judge_times(&fast).is_empty());
    let warnings = judge_times(&slow);
    assert_eq!(warnings.len(), 3);
    assert!(verdict(&warnings, &[]));
    assert!(!verdict(&[], &[String::from("K1: failed")]));
}

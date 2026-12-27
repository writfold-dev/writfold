//! The matcher over bytes, as a draft for the RFC beside this file.
//!
//!     match_draft small          every hay of up to 4 characters against every
//!                                needle of up to 3, over an alphabet whose
//!                                encodings share bytes
//!     match_draft time [FILE]    a key at a time on 100,000 paths (made here,
//!                                or one a line from FILE) and on 500 names
//!
//! One file, no crate, called by nothing. The functions under "the draft"
//! are written as the proved kernels are: over `&[u8]`, with plain loops.
//! The functions under "today" are a copy of `paths/rank.rs` of the view, to
//! compare against.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// Counts what is asked of the allocator, to say what a key costs.
struct Counted;
static ASKED: AtomicU64 = AtomicU64::new(0);
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ASKED.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        unsafe { System.dealloc(at, layout) }
    }
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ASKED.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(at, layout, size) }
    }
}
#[global_allocator]
static ALLOCATOR: Counted = Counted;

// ---------------------------------------------------------------- the draft

/// An ASCII letter in lower case; every other byte as it is.
#[inline]
fn low(byte: u8) -> u8 {
    if byte.is_ascii_uppercase() {
        byte | 0x20
    } else {
        byte
    }
}

/// The bytes a text holds, as a set of 64: one bit for each byte's last
/// six bits. A text that holds a needle holds each of its bytes, so a
/// needle with a bit the text lacks does not match.
fn set_of(text: &[u8]) -> u64 {
    let mut set = 0;
    let mut i = 0;
    while i < text.len() {
        set |= 1_u64 << (low(text[i]) & 63);
        i += 1;
    }
    set
}

/// Whether a byte is the first of a character.
#[inline]
fn first(byte: u8) -> bool {
    byte & 0xC0 != 0x80
}

/// The byte after the character that begins at `at`.
fn unit_end(text: &[u8], at: usize) -> usize {
    let mut end = at + 1;
    while end < text.len() && !first(text[end]) {
        end += 1;
    }
    end
}

/// Whether `hay` holds the bytes `unit` at `at`, whatever the case of its
/// ASCII letters. `unit` is in lower case.
#[inline]
fn here(hay: &[u8], at: usize, unit: &[u8]) -> bool {
    if at + unit.len() > hay.len() {
        return false;
    }
    let mut k = 0;
    while k < unit.len() {
        if low(hay[at + k]) != unit[k] {
            return false;
        }
        k += 1;
    }
    true
}

/// The first place at or after `from` where `hay` holds `unit`.
fn find(hay: &[u8], from: usize, unit: &[u8]) -> Option<usize> {
    let mut at = from;
    while at + unit.len() <= hay.len() {
        if here(hay, at, unit) {
            return Some(at);
        }
        at += 1;
    }
    None
}

/// The last place where `hay` holds `unit` and ends at or before `until`.
fn find_back(hay: &[u8], until: usize, unit: &[u8]) -> Option<usize> {
    if unit.len() > until {
        return None;
    }
    let mut at = until - unit.len();
    loop {
        if here(hay, at, unit) {
            return Some(at);
        }
        if at == 0 {
            return None;
        }
        at -= 1;
    }
}

/// Whether `hay` holds the characters of `needle` in order.
fn in_order(hay: &[u8], needle: &[u8]) -> bool {
    let (mut at, mut i) = (0, 0);
    while i < needle.len() {
        let j = unit_end(needle, i);
        match find(hay, at, &needle[i..j]) {
            Some(found) => at = found + (j - i),
            None => return false,
        }
        i = j;
    }
    true
}

/// Where `hay` holds `needle` as one run.
fn run_at(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    find(hay, 0, needle)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    Exact,
    First,
    NameRun,
    PathFirst,
    PathRun,
    NameOrder,
    PathOrder,
}

/// The class of the path `hay`, whose name begins at `name`, for `needle`.
/// `runs`: the source takes a run only.
fn class(hay: &[u8], name: usize, needle: &[u8], runs: bool) -> Option<Class> {
    let holds = if runs { run_at(hay, needle).is_some() } else { in_order(hay, needle) };
    if !holds {
        return None;
    }
    let tail = &hay[name..];
    Some(if tail.len() == needle.len() && here(tail, 0, needle) {
        Class::Exact
    } else if here(tail, 0, needle) {
        Class::First
    } else if run_at(tail, needle).is_some() {
        Class::NameRun
    } else if here(hay, 0, needle) {
        Class::PathFirst
    } else if run_at(hay, needle).is_some() {
        Class::PathRun
    } else if in_order(tail, needle) {
        Class::NameOrder
    } else {
        Class::PathOrder
    })
}

/// The bytes of `hay` that matched, as ranges in order. A run is one
/// range. Letters in order are looked for from the end, so that they
/// gather at the name.
fn marks(hay: &[u8], name: usize, needle: &[u8], class: Class, out: &mut Vec<(usize, usize)>) {
    out.clear();
    if needle.is_empty() {
        return;
    }
    let from = match class {
        Class::Exact | Class::First | Class::NameRun | Class::NameOrder => name,
        Class::PathFirst | Class::PathRun | Class::PathOrder => 0,
    };
    let text = &hay[from..];
    match class {
        Class::Exact | Class::First | Class::NameRun | Class::PathFirst | Class::PathRun => {
            if let Some(at) = run_at(text, needle) {
                out.push((from + at, from + at + needle.len()));
            }
        }
        Class::NameOrder | Class::PathOrder => {
            // The characters of the needle, last first.
            let mut until = text.len();
            let mut j = needle.len();
            while j > 0 {
                let mut i = j - 1;
                while i > 0 && !first(needle[i]) {
                    i -= 1;
                }
                let Some(at) = find_back(text, until, &needle[i..j]) else {
                    out.clear();
                    return;
                };
                let (a, b) = (from + at, from + at + (j - i));
                match out.last_mut() {
                    Some(last) if last.0 == b => last.0 = a,
                    _ => out.push((a, b)),
                }
                until = at;
                j = i;
            }
            out.reverse();
        }
    }
}

/// Every candidate's path in lower case in one run of bytes, where each
/// ends, and where its name begins.
struct Store {
    bytes: Vec<u8>,
    ends: Vec<u32>,
    names: Vec<u32>,
    sets: Vec<u64>,
}

impl Store {
    fn of(paths: &[String]) -> Store {
        let mut store = Store { bytes: Vec::new(), ends: Vec::new(), names: Vec::new(), sets: Vec::new() };
        for path in paths {
            let start = store.bytes.len();
            let bare = path.strip_suffix('/').unwrap_or(path);
            let name = bare.rfind('/').map_or(0, |slash| slash + 1);
            store.bytes.extend(path.bytes().map(low));
            store.ends.push(store.bytes.len() as u32);
            store.names.push((start + name) as u32);
            store.sets.push(set_of(path.as_bytes()));
        }
        store
    }

    fn get(&self, index: u32) -> (&[u8], usize) {
        let index = index as usize;
        let start = if index == 0 { 0 } else { self.ends[index - 1] as usize };
        (&self.bytes[start..self.ends[index] as usize], self.names[index] as usize - start)
    }
}

/// What is kept between two keys of one word: the letters, the candidates
/// that held them, and room for the keys. Nothing is allocated for a
/// candidate.
struct Held {
    letters: Vec<u8>,
    live: Vec<u32>,
    keys: Vec<u64>,
    whole: bool,
    /// The candidates whose bytes the last key read.
    read: usize,
}

const KEPT: usize = 200;

/// One key: the rows for `letters`, best first, and how many match. When
/// `letters` goes on from the letters held, only the candidates that held
/// those are looked at.
fn key(store: &Store, held: &mut Held, letters: &[u8], runs: bool) -> usize {
    let on = held.whole && letters.len() >= held.letters.len() && letters.starts_with(&held.letters);
    if !on {
        held.live.clear();
        held.live.extend(0..store.ends.len() as u32);
    }
    held.keys.clear();
    held.read = 0;
    let wanted = set_of(letters);
    let mut kept = 0;
    for at in 0..held.live.len() {
        let index = held.live[at];
        if wanted & !store.sets[index as usize] != 0 {
            continue;
        }
        held.read += 1;
        let (hay, name) = store.get(index);
        if let Some(class) = class(hay, name, letters, runs) {
            held.live[kept] = index;
            kept += 1;
            // With no letters the source's own order stands alone.
            let length = if letters.is_empty() { 0 } else { hay.len() as u64 };
            held.keys.push((class as u64) << 56 | length << 32 | index as u64);
        }
    }
    held.live.truncate(kept);
    held.letters.clear();
    held.letters.extend_from_slice(letters);
    held.whole = true;
    let all = held.keys.len();
    if all > KEPT {
        held.keys.select_nth_unstable(KEPT);
        held.keys.truncate(KEPT);
    }
    held.keys.sort_unstable();
    all
}

// -------------------------------------------------------------------- today
// A copy of crates/writfold-harness-view/src/paths/rank.rs, to compare with.

mod today {
    const KEPT: usize = 200;

    #[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
    enum Class {
        NameRun,
        PathRun,
        NameOrder,
        PathOrder,
    }

    fn same(one: char, other: char) -> bool {
        one.eq_ignore_ascii_case(&other)
            || !(one.is_ascii() && other.is_ascii()) && one.to_lowercase().eq(other.to_lowercase())
    }

    fn run(text: &str, wanted: &str) -> Option<(usize, usize)> {
        if wanted.is_ascii() {
            let wanted = wanted.as_bytes();
            let Some(first) = wanted.first() else {
                return Some((0, 0));
            };
            let text = text.as_bytes();
            return (text.iter().enumerate())
                .filter(|(_, byte)| byte.eq_ignore_ascii_case(first))
                .find(|&(at, _)| {
                    (text.get(at..at.saturating_add(wanted.len())))
                        .is_some_and(|held| held.eq_ignore_ascii_case(wanted))
                })
                .map(|(at, _)| (at, at.saturating_add(wanted.len())));
        }
        text.char_indices().find_map(|(at, _)| {
            let rest = text.get(at..)?;
            let mut held = rest.char_indices();
            let mut end = at;
            for letter in wanted.chars() {
                let (from, c) = held.next().filter(|(_, c)| same(*c, letter))?;
                end = at.saturating_add(from).saturating_add(c.len_utf8());
            }
            Some((at, end))
        })
    }

    fn ordered(text: &str, wanted: &str) -> bool {
        if wanted.is_ascii() {
            let mut held = text.bytes().enumerate().rev();
            return wanted
                .bytes()
                .rev()
                .all(|letter| held.find(|(_, byte)| byte.eq_ignore_ascii_case(&letter)).is_some());
        }
        let mut held = text.char_indices().rev();
        wanted.chars().rev().all(|letter| held.find(|(_, c)| same(*c, letter)).is_some())
    }

    fn name_at(path: &str) -> usize {
        let name = path.strip_suffix('/').unwrap_or(path);
        name.rfind('/').map_or(0, |slash| slash.saturating_add(1))
    }

    fn class(path: &str, letters: &str) -> Option<Class> {
        if !ordered(path, letters) {
            return None;
        }
        let name = path.get(name_at(path)..).unwrap_or(path);
        Some(if run(name, letters).is_some() {
            Class::NameRun
        } else if run(path, letters).is_some() {
            Class::PathRun
        } else if ordered(name, letters) {
            Class::NameOrder
        } else {
            Class::PathOrder
        })
    }

    pub fn matching<'a>(files: impl Iterator<Item = &'a String>, letters: &str) -> (Vec<String>, usize) {
        let mut found: Vec<(Class, usize, &String)> =
            files.filter_map(|path| Some((class(path, letters)?, path.len(), path))).collect();
        let all = found.len();
        if all > KEPT {
            found.select_nth_unstable(KEPT);
            found.truncate(KEPT);
        }
        found.sort_unstable();
        let rows = found.into_iter().map(|(_, _, path)| path.clone());
        (rows.collect(), all)
    }
}

// ---------------------------------------------------- every small case

/// The same questions asked of characters, with no bytes in sight.
mod plain {
    pub fn fold(c: char) -> char {
        c.to_ascii_lowercase()
    }
    pub fn sub(n: &[char], hay: &[char]) -> bool {
        let mut at = 0;
        n.iter().all(|c| match hay[at..].iter().position(|h| fold(*h) == *c) {
            Some(found) => {
                at += found + 1;
                true
            }
            None => false,
        })
    }
    pub fn pre(n: &[char], hay: &[char]) -> bool {
        hay.len() >= n.len() && n.iter().zip(hay).all(|(c, h)| fold(*h) == *c)
    }
    pub fn run(n: &[char], hay: &[char]) -> bool {
        (0..=hay.len()).any(|at| pre(n, &hay[at..]))
    }
}

fn strings(alphabet: &[char], most: usize) -> Vec<Vec<char>> {
    let mut all = vec![Vec::new()];
    let mut last = vec![Vec::new()];
    for _ in 0..most {
        let mut next = Vec::new();
        for held in &last {
            for c in alphabet {
                let mut longer: Vec<char> = held.clone();
                longer.push(*c);
                next.push(longer);
            }
        }
        all.extend(next.iter().cloned());
        last = next;
    }
    all
}

fn small() -> Result<(), String> {
    // é C3 A9, í C3 AD, 中 E4 B8 AD: í and 中 end in one byte, é and í
    // begin with one. 😀 is four bytes. `/` divides a folder from a name.
    let alphabet = ['a', 'A', '/', 'é', 'í', '中', '😀'];
    let hays = strings(&alphabet, 4);
    let needles: Vec<Vec<char>> =
        strings(&alphabet, 3).into_iter().filter(|n| n.iter().all(|c| !c.is_ascii_uppercase())).collect();
    let (mut pairs, mut matched, mut ranges) = (0_u64, 0_u64, 0_u64);
    let mut out = Vec::new();
    for hay in &hays {
        let text: String = hay.iter().collect();
        let bytes = text.as_bytes();
        let bare = text.strip_suffix('/').unwrap_or(&text);
        let name = bare.rfind('/').map_or(0, |slash| slash + 1);
        let name_chars = text[..name].chars().count();
        for needle in &needles {
            pairs += 1;
            let wanted: String = needle.iter().collect();
            let n = wanted.as_bytes();
            let fail = |what: &str| Err(format!("{what}: hay {text:?}, needle {wanted:?}"));
            // The bytes answer what the characters answer.
            if in_order(bytes, n) != plain::sub(needle, hay) {
                return fail("in order");
            }
            if run_at(bytes, n).is_some() != plain::run(needle, hay) {
                return fail("a run");
            }
            if here(bytes, 0, n) != plain::pre(needle, hay) {
                return fail("a beginning");
            }
            // The cheap look never refuses a match.
            if in_order(bytes, n) && set_of(n) & !set_of(bytes) != 0 {
                return fail("the cheap look");
            }
            // A longer needle that holds means the shorter one held.
            if needle.len() > 1 && in_order(bytes, n) {
                let shorter: String = needle[..needle.len() - 1].iter().collect();
                if !in_order(bytes, shorter.as_bytes()) {
                    return fail("narrowing");
                }
            }
            for runs in [false, true] {
                let Some(found) = class(bytes, name, n, runs) else {
                    continue;
                };
                matched += 1;
                let tail = &hay[name_chars..];
                let exact = tail.len() == needle.len() && plain::pre(needle, tail);
                if (found == Class::Exact) != exact {
                    return fail("exact");
                }
                if (found == Class::First) != (!exact && plain::pre(needle, tail)) {
                    return fail("first");
                }
                if runs && found > Class::PathRun {
                    return fail("a run only");
                }
                if found == Class::PathFirst && !plain::pre(needle, hay) {
                    return fail("the path's start");
                }
                if found == Class::PathRun && plain::pre(needle, hay) {
                    return fail("inside, and at the start");
                }
                // The marks: in order, apart, on whole characters, and
                // what they hold is the needle.
                marks(bytes, name, n, found, &mut out);
                let mut held = String::new();
                let mut last = 0;
                for &(a, b) in &out {
                    ranges += 1;
                    if a < last || a >= b || !text.is_char_boundary(a) || !text.is_char_boundary(b) {
                        return fail("a mark off a character");
                    }
                    held.push_str(&text[a..b]);
                    last = b;
                }
                if !needle.is_empty() && held.to_ascii_lowercase() != wanted {
                    return fail("the marks are not the needle");
                }
            }
        }
    }
    println!(
        "SMALL ok: {} hays x {} needles = {pairs} pairs, {matched} classes, {ranges} marks on whole characters",
        hays.len(),
        needles.len()
    );
    Ok(())
}

// --------------------------------------------------------------- the timing

struct Lcg(u64);
impl Lcg {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % below
    }
}

/// Paths as a source tree has them: a few hundred words, folders two to
/// six deep, names of one or two words with an ending.
fn made(count: usize) -> Vec<String> {
    let mut rng = Lcg(0x5eed);
    let letters = b"etaoinsrhldcumfpgwybvk";
    let mut words: Vec<String> = Vec::new();
    for known in ["src", "main", "lib", "core", "index", "kb", "test", "mod", "view", "agent"] {
        words.push(known.to_owned());
    }
    while words.len() < 400 {
        let len = 3 + rng.next(7);
        words.push((0..len).map(|_| letters[rng.next(letters.len())] as char).collect());
    }
    let endings = ["rs", "md", "toml", "lean", "tla", "py", "json", "txt"];
    let mut paths = Vec::with_capacity(count);
    while paths.len() < count {
        let mut path = String::new();
        for _ in 0..2 + rng.next(5) {
            path.push_str(&words[rng.next(words.len())]);
            path.push('/');
        }
        path.push_str(&words[rng.next(words.len())]);
        if rng.next(3) == 0 {
            path.push('_');
            path.push_str(&words[rng.next(words.len())]);
        }
        path.push('.');
        path.push_str(endings[rng.next(endings.len())]);
        paths.push(path);
    }
    paths
}

fn ms(from: Instant) -> f64 {
    from.elapsed().as_secs_f64() * 1000.0
}

fn time(file: Option<&str>) -> Result<(), String> {
    let paths: Vec<String> = match file {
        Some(file) if !file.is_empty() => std::fs::read_to_string(file)
            .map_err(|e| format!("{file}: {e}"))?
            .lines()
            .map(str::to_owned)
            .collect(),
        _ => made(100_000),
    };
    let bytes: usize = paths.iter().map(String::len).sum();
    let began = Instant::now();
    let store = Store::of(&paths);
    println!("{} paths, {} bytes; taken in once in {:.1} ms", paths.len(), bytes, ms(began));
    let mut held = Held { letters: Vec::new(), live: Vec::new(), keys: Vec::new(), whole: false, read: 0 };
    println!("letters      match   today ms   every path ms   typed on ms    read   asked   same");
    for word in ["srcmain", "kbidx", "viewtest.rs", "zzq"] {
        held.whole = false;
        for end in 1..=word.len() {
            let letters = &word[..end];
            // Best of five each, as a key's cost and not the machine's noise.
            let (mut today_ms, mut fresh_ms, mut on_ms) = (f64::MAX, f64::MAX, f64::MAX);
            let mut rows = (Vec::new(), 0);
            for _ in 0..5 {
                let began = Instant::now();
                rows = today::matching(paths.iter(), letters);
                today_ms = today_ms.min(ms(began));
            }
            let before = (held.letters.clone(), held.live.clone());
            let mut all = 0;
            for _ in 0..5 {
                held.whole = false;
                let began = Instant::now();
                all = key(&store, &mut held, letters.as_bytes(), false);
                fresh_ms = fresh_ms.min(ms(began));
            }
            let mut asked = 0;
            for _ in 0..5 {
                held.letters.clone_from(&before.0);
                held.live.clone_from(&before.1);
                held.whole = end > 1;
                let began = Instant::now();
                let before = ASKED.load(Ordering::Relaxed);
                all = key(&store, &mut held, letters.as_bytes(), false);
                asked = ASKED.load(Ordering::Relaxed) - before;
                on_ms = on_ms.min(ms(began));
            }
            // The draft tells an exact name and a beginning apart, which
            // today's four classes do not, so the rows may differ in
            // order; the count may not.
            let same = all == rows.1;
            println!(
                "{letters:<12} {all:>6}   {today_ms:>8.2}   {fresh_ms:>13.2}   {on_ms:>11.2}   {:>5}   {asked:>5}   {}",
                held.read,
                if same { "count" } else { "COUNT DIFFERS" }
            );
            // A key that goes on from the last reads no candidate that
            // did not hold the letters before, and asks for no memory.
            if end > 1 && (held.read > before.1.len() || asked != 0) {
                return Err(format!("{letters}: read {} of {} held, asked {asked}", held.read, before.1.len()));
            }
            if !same {
                return Err(format!("{letters}: today {} match, the draft {all}", rows.1));
            }
        }
    }
    // 500 names, as skills are: a run only.
    let names: Vec<String> = made(500).into_iter().map(|p| p.replace('/', "-")).collect();
    let small = Store::of(&names);
    let mut held = Held { letters: Vec::new(), live: Vec::new(), keys: Vec::new(), whole: false, read: 0 };
    let mut worst = 0.0_f64;
    for word in ["main", "kb", "view-test", "e"] {
        for end in 1..=word.len() {
            held.whole = false;
            let began = Instant::now();
            key(&small, &mut held, word[..end].as_bytes(), true);
            worst = worst.max(ms(began));
        }
    }
    println!("500 names, a run only: the slowest key {worst:.3} ms");
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let done = match args.get(1).map(String::as_str) {
        Some("small") => small(),
        Some("time") => time(args.get(2).map(String::as_str)),
        _ => Err("usage: match_draft small | time [FILE]".to_owned()),
    };
    if let Err(why) = done {
        eprintln!("FAIL {why}");
        std::process::exit(1);
    }
}

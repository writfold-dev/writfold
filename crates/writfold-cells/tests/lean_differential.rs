//! Differential & property tests locking `crates/writfold-cells` 1:1 against the
//! pure-integer Lean 4 specification & native CLI `proofs/cells/Main.lean`
//! (`cells-calc`, #1923).

use std::io::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use writfold_cells::{
    cut::{End, keep},
    row::{Kind, Part, Span as RowSpan, min_width, place, slot_width},
    sticky::{
        MIN_VIEWPORT, STICKY_HEIGHT, Span as StickySpan, is_pre_cut, next_prompt, prev_prompt,
        resolve,
    },
};

struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0
    }

    fn range(&mut self, bound: usize) -> usize {
        if bound == 0 {
            return 0;
        }
        usize::try_from(self.next_u64() >> 33).unwrap_or(0) % bound
    }

    fn bit(&mut self) -> bool {
        (self.next_u64() >> 63) != 0
    }
}

fn encode_nats(xs: &[usize]) -> String {
    if xs.is_empty() {
        return "-".to_owned();
    }
    xs.iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

fn encode_parts(parts: &[Part]) -> String {
    if parts.is_empty() {
        return "-".to_owned();
    }
    parts
        .iter()
        .map(|p| {
            let k = match p.kind {
                Kind::Fixed => "F",
                Kind::Grows => "G",
                Kind::Yields => "Y",
            };
            format!(
                "{}:{}:{}:{}:{k}:{}:{}",
                p.want,
                p.least,
                p.reserve,
                p.gap,
                p.rank,
                u8::from(p.stays)
            )
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn encode_sticky_spans(spans: &[StickySpan]) -> String {
    if spans.is_empty() {
        return "-".to_owned();
    }
    spans
        .iter()
        .map(|s| format!("{}:{}", s.start, s.end))
        .collect::<Vec<_>>()
        .join(";")
}

fn format_row_spans(spans: &[Option<RowSpan>]) -> String {
    if spans.is_empty() {
        return "-".to_owned();
    }
    spans
        .iter()
        .map(|opt| match opt {
            None => "_".to_owned(),
            Some(s) => format!("{}:{}", s.start, s.width),
        })
        .collect::<Vec<_>>()
        .join(";")
}

fn fmt_opt(v: Option<usize>) -> String {
    v.map_or_else(|| "_".to_owned(), |n| n.to_string())
}

fn parse_part(tok: &str) -> Part {
    let fields: Vec<&str> = tok.split(':').collect();
    let get = |i: usize| fields.get(i).and_then(|s| s.parse().ok()).unwrap_or(0);
    let kind = match fields.get(4).copied() {
        Some("G") => Kind::Grows,
        Some("Y") => Kind::Yields,
        _ => Kind::Fixed,
    };
    Part {
        want: get(0),
        least: get(1),
        reserve: get(2),
        gap: get(3),
        kind,
        rank: u8::try_from(get(5)).unwrap_or(u8::MAX),
        stays: matches!(fields.get(6).copied(), Some("1" | "true")),
    }
}

fn eval_sticky_cmd(spans_csv: &str, top_s: &str, vp_s: &str) -> String {
    let sp: Vec<StickySpan> = if spans_csv == "-" {
        Vec::new()
    } else {
        spans_csv
            .split(';')
            .map(|tok| {
                let (s, e) = tok.split_once(':').unwrap_or(("0", "0"));
                StickySpan {
                    start: s.parse().unwrap_or(0),
                    end: e.parse().unwrap_or(0),
                }
            })
            .collect()
    };
    let top: usize = top_s.parse().unwrap_or(0);
    let vp: usize = vp_s.parse().unwrap_or(0);
    let l = resolve(&sp, top, vp);
    format!(
        "{},{},{},{},{},{},{}",
        fmt_opt(l.pinned),
        l.sticky_rows,
        l.body_start,
        l.body_rows,
        l.scrolled_past,
        fmt_opt(prev_prompt(&sp, top)),
        fmt_opt(next_prompt(&sp, top))
    )
}

fn eval_rust_cmd(line: &str) -> String {
    let parts: Vec<&str> = line.split(' ').collect();
    match parts.as_slice() {
        ["ping"] => "ok".to_owned(),
        ["cut", widths_csv, room_s, mark_s, end_s] => {
            let ws: Vec<usize> = if *widths_csv == "-" {
                Vec::new()
            } else {
                widths_csv
                    .split(',')
                    .filter_map(|t| t.parse().ok())
                    .collect()
            };
            let end = if *end_s == "F" { End::Front } else { End::Back };
            let res = keep(
                &ws,
                room_s.parse().unwrap_or(0),
                mark_s.parse().unwrap_or(0),
                end,
            );
            format!("{},{}", res.count, u8::from(res.marked))
        }
        ["row", width_s, parts_csv] => {
            let ps: Vec<Part> = if *parts_csv == "-" {
                Vec::new()
            } else {
                parts_csv.split(';').map(parse_part).collect()
            };
            format_row_spans(&place(width_s.parse().unwrap_or(0), &ps))
        }
        ["sticky", spans_csv, top_s, vp_s] => eval_sticky_cmd(spans_csv, top_s, vp_s),
        _ => "err".to_owned(),
    }
}

#[test]
fn rust_matches_recorded_lean_differential_vectors() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../proofs/cells");
    let input = std::fs::read_to_string(dir.join("differential_vectors.in"))?;
    let expected = std::fs::read_to_string(dir.join("differential_vectors.out"))?;
    let cmds: Vec<&str> = input.lines().filter(|l| !l.trim().is_empty()).collect();
    let wants: Vec<&str> = expected.lines().collect();
    assert_eq!(cmds.len(), wants.len(), "vector in/out line count mismatch");
    assert!(
        cmds.len() >= 150,
        "expected >= 150 locked differential vectors"
    );
    for (idx, (cmd, want)) in cmds.iter().zip(&wants).enumerate() {
        assert_eq!(eval_rust_cmd(cmd), *want, "vector #{}: {cmd:?}", idx + 1);
    }
    Ok(())
}

fn prop_cut(rng: &mut Rng, cmds: &mut Vec<String>, rust: &mut Vec<String>) {
    for _ in 0..500 {
        let len = rng.range(12);
        let ws: Vec<usize> = (0..len).map(|_| rng.range(5)).collect();
        let (room, mark) = (rng.range(30), rng.range(5));
        let end = if rng.bit() { End::Front } else { End::Back };
        let res = keep(&ws, room, mark, end);
        assert!(res.count <= len);
        let total: usize = ws.iter().sum();
        if total <= room {
            assert_eq!((res.count, res.marked), (len, false));
        }
        let kept: usize = match end {
            End::Back => ws.iter().take(res.count).sum(),
            End::Front => ws.iter().rev().take(res.count).sum(),
        };
        assert!(kept + if res.marked { mark } else { 0 } <= room);
        if res.marked && res.count < len {
            let next_w = match end {
                End::Back => ws.get(res.count).copied().unwrap_or(0),
                End::Front => ws.get(len - 1 - res.count).copied().unwrap_or(0),
            };
            assert!(kept + next_w + mark > room);
        }
        let end_s = if end == End::Front { "F" } else { "B" };
        cmds.push(format!("cut {} {room} {mark} {end_s}", encode_nats(&ws)));
        rust.push(format!("{},{}", res.count, u8::from(res.marked)));
    }
}

fn prop_row(rng: &mut Rng, cmds: &mut Vec<String>, rust: &mut Vec<String>) {
    for _ in 0..500 {
        let (len, width) = (rng.range(8), rng.range(60));
        let parts: Vec<Part> = (0..len)
            .map(|_| Part {
                want: rng.range(16),
                least: rng.range(10),
                reserve: rng.range(16),
                gap: rng.range(4),
                kind: [Kind::Fixed, Kind::Grows, Kind::Yields][rng.range(3)],
                rank: u8::try_from(rng.range(6)).unwrap_or(0),
                stays: rng.bit(),
            })
            .collect();
        let placed = place(width, &parts);
        assert_eq!(placed.len(), parts.len());
        let mut prev_end: Option<usize> = None;
        for (p, sp) in parts.iter().zip(&placed) {
            assert!(min_width(p) <= slot_width(p));
            if let Some(s) = sp {
                assert!(s.start + s.width <= width);
                if let Some(pe) = prev_end {
                    assert!(pe + p.gap <= s.start);
                }
                prev_end = Some(s.start + s.width);
            }
        }
        let moved: Vec<Part> = parts
            .iter()
            .map(|p| Part {
                want: if p.want <= p.reserve {
                    rng.range(p.reserve + 1)
                } else {
                    p.want
                },
                ..*p
            })
            .collect();
        assert_eq!(place(width, &moved), placed);
        cmds.push(format!("row {width} {}", encode_parts(&parts)));
        rust.push(format_row_spans(&placed));
    }
}

fn prop_sticky(rng: &mut Rng, cmds: &mut Vec<String>, rust: &mut Vec<String>) {
    for _ in 0..500 {
        let len = rng.range(8);
        let (mut spans, mut cur) = (Vec::with_capacity(len), rng.range(4));
        for _ in 0..len {
            let start = cur + rng.range(6);
            let end = start + 1 + rng.range(4);
            spans.push(StickySpan { start, end });
            cur = end;
        }
        let (top, vp) = (rng.range(cur + 6), rng.range(24));
        let l = resolve(&spans, top, vp);
        assert_eq!(l.sticky_rows + l.body_rows, vp);
        assert_eq!(l.pinned.is_some(), l.sticky_rows == STICKY_HEIGHT);
        assert_eq!(l.body_start, top + l.sticky_rows);
        if spans.is_empty() || top == 0 || vp < MIN_VIEWPORT {
            assert!(l.pinned.is_none());
        }
        for sp in &spans {
            assert!(l.sticky_rows == 0 || sp.end <= top || top + l.sticky_rows <= sp.start);
            assert!(!is_pre_cut(*sp, None) && is_pre_cut(*sp, Some(top)) == (sp.end <= top));
        }
        let (p, n) = (prev_prompt(&spans, top), next_prompt(&spans, top));
        assert!(p.is_none_or(|s| s < top && resolve(&spans, s, vp).pinned.is_none()));
        assert!(n.is_none_or(|s| s > top && resolve(&spans, s, vp).pinned.is_none()));
        cmds.push(format!("sticky {} {top} {vp}", encode_sticky_spans(&spans)));
        rust.push(format!(
            "{},{},{},{},{},{},{}",
            fmt_opt(l.pinned),
            l.sticky_rows,
            l.body_start,
            l.body_rows,
            l.scrolled_past,
            fmt_opt(p),
            fmt_opt(n)
        ));
    }
}

#[test]
fn randomized_properties_and_optional_live_lean_oracle() -> Result<(), Box<dyn std::error::Error>> {
    let mut rng = Rng(0xC311_5EED_2026_1923);
    let (mut cmds, mut rust) = (Vec::with_capacity(1_500), Vec::with_capacity(1_500));
    prop_cut(&mut rng, &mut cmds, &mut rust);
    prop_row(&mut rng, &mut cmds, &mut rust);
    prop_sticky(&mut rng, &mut cmds, &mut rust);

    if let Some(bin) = std::env::var_os("WRITFOLD_CELLS_LEAN_BIN") {
        let mut child = Command::new(bin)
            .arg("batch")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            for cmd in &cmds {
                writeln!(stdin, "{cmd}")?;
            }
        }
        let output = child.wait_with_output()?;
        assert!(output.status.success(), "cells-calc batch failed");
        let stdout = String::from_utf8(output.stdout)?;
        let lean_lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(lean_lines.len(), rust.len());
        for (idx, ((cmd, r), l)) in cmds.iter().zip(&rust).zip(&lean_lines).enumerate() {
            assert_eq!(r.as_str(), *l, "live Lean divergence #{}: {cmd}", idx + 1);
        }
    }
    Ok(())
}

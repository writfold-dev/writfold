use super::*;

/// The rows' text, fill, chrome and joins: everything but the tones.
fn bare(rows: &[Line]) -> Vec<(&str, Fill, usize, Join)> {
    (rows.iter())
        .map(|row| (row.text.as_str(), row.fill, row.chrome, row.joins))
        .collect()
}

fn coloured(rows: &[Line], tone: Tone) -> Vec<&str> {
    (rows.iter())
        .flat_map(Line::runs)
        .filter(|(t, _)| *t == tone)
        .map(|(_, text)| text)
        .collect()
}

fn diff(rows: &[(&str, Fill)]) -> Vec<Line> {
    (rows.iter())
        .map(|(text, fill)| Line::new(Tone::Plain, *text).filled(*fill))
        .collect()
}

/// A row inside a long comment is a comment, though the rows alone would
/// read it as code.
#[test]
fn a_diff_is_coloured_from_the_whole_file() {
    let after = "fn a() {}\n/*\nlet x = 2;\n*/\n";
    let want = Want::Edit {
        path: "a.rs".into(),
        rows: vec!["3 - let x = 1;".into(), "3 + let x = 2;".into()],
    };
    let mut rows = diff(&[
        ("       3 - let x = 1;", Fill::Removed),
        ("       3 + let x = 2;", Fill::Added),
    ]);
    let plain = rows.clone();
    apply(&mut rows, &want.paint(Some(after)));
    assert_eq!(bare(&rows), bare(&plain));
    assert_eq!(
        coloured(&rows, Tone::SynComment),
        ["let x = 1;", "let x = 2;"]
    );
}

#[test]
fn a_file_that_does_not_hold_the_rows_leaves_them_plain() {
    let want = Want::Edit {
        path: "a.rs".into(),
        rows: vec!["1 - let x = 1;".into(), "1 + let x = 2;".into()],
    };
    for file in [None, Some("let y = 3;\n"), Some("")] {
        assert_eq!(want.paint(file), Painted::default(), "{file:?}");
    }
}

#[test]
fn a_box_is_coloured_from_the_file_as_it_stands() {
    let want = Want::Change {
        path: "a.py".into(),
        rows: vec!["- return 1".into(), "+ return None  # gone".into()],
    };
    let painted = want.paint(Some("def f():\n    return 1\n"));
    let mut rows = diff(&[
        ("│  - return 1", Fill::Removed),
        ("│  + return None  # gone", Fill::Added),
    ]);
    apply(&mut rows, &painted);
    assert_eq!(coloured(&rows, Tone::SynKeyword), ["return", "return"]);
    assert_eq!(coloured(&rows, Tone::SynComment), ["# gone"]);
}

/// Any text, in any width: the rows of a fenced block are the same with and
/// without colour.
#[test]
fn a_fence_keeps_its_rows_whatever_it_holds() {
    const PIECES: [&str; 18] = [
        "fn ",
        "a",
        " ",
        "\t",
        "\n",
        "\"",
        "//",
        "/*",
        "*/",
        "界",
        "e\u{301}",
        "👩\u{200d}👧",
        "(",
        "}",
        "\u{1b}",
        "let x = 1;",
        "│ ",
        "- ",
    ];
    let mut seed = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        usize::try_from(seed % 1_000_003).unwrap_or(0) % below
    };
    for _ in 0..400 {
        let code: String = (0..next(80))
            .filter_map(|_| PIECES.get(next(PIECES.len())).copied())
            .collect();
        let text = crate::drawn::reply(&format!("```rust\n{code}\n```"));
        let room = crate::layout::Room {
            draw: crate::markdown::Draw::Full,
            width: 8 + next(60),
            measure: |_| 1,
        };
        let from = crate::markdown::Resume::default();
        let mut rows: Vec<Line> = (crate::markdown::rows(&text, from, false, true, room))
            .into_iter()
            .map(|row| row.line)
            .collect();
        let plain = rows.clone();
        apply(&mut rows, &Want::Fences { at: 0, text }.paint(None));
        assert_eq!(bare(&rows), bare(&plain), "{code:?}");
    }
}

/// An answer is looked through once: tokens with no fence's mark in them ask
/// for nothing, and a mark that arrives in two pieces is seen.
#[test]
fn a_growing_answer_asks_once_for_each_fence_that_closes() {
    use crate::scene::Scene;
    use writfold_harness::{event::View, id::AgentId};
    let mut scene = Scene::default();
    let mut asked = Vec::new();
    for piece in [
        "Like ",
        "this:\n\n``",
        "`rust\nlet a",
        " = 1;\n``",
        "`",
        "\nthen ",
        "more",
    ] {
        scene.apply(&View::Text {
            agent: AgentId::MAIN,
            text: piece.into(),
        });
        asked.push(scene.colour_jobs().len());
    }
    assert_eq!(asked, [0, 0, 0, 0, 0, 1, 0]);
}

/// Finding a row's line must not search the lines: a long fence that is not
/// coloured before long ones that are, streamed on, stays cheap.
#[test]
fn rows_that_hold_no_known_code_cost_no_search_of_it() {
    let code: String = (0..4_000)
        .map(|n| format!("let value_{n} = {n};\n"))
        .collect();
    let text = format!(
        "```text\n{}```\n```rust\n{code}```",
        "a log line\n".repeat(20_000)
    );
    let room = crate::layout::Room {
        draw: crate::markdown::Draw::Full,
        width: 100,
        measure: |_| 1,
    };
    let from = crate::markdown::Resume::default();
    let mut rows: Vec<Line> = (crate::markdown::rows(&text, from, false, true, room))
        .into_iter()
        .map(|row| row.line)
        .collect();
    let painted = Want::Fences { at: 0, text }.paint(None);
    let started = std::time::Instant::now();
    apply(&mut rows, &painted);
    let took = started.elapsed();
    // Searching every line for every row was 80 million comparisons here.
    assert!(took.as_secs() < 2, "{took:?}");
    assert_eq!(coloured(&rows, Tone::SynKeyword).len(), 8_000);
}

/// A text laid again only at its tail has the colours of one laid whole.
#[test]
fn a_grown_text_is_coloured_as_a_whole_one() {
    use crate::{cache::LineCache, scene::Scene};
    use writfold_harness::{event::View, id::AgentId};
    let room = crate::layout::Room {
        draw: crate::markdown::Draw::Full,
        width: 30,
        measure: |_| 1,
    };
    let pieces = [
        "```rust\nfn a() { let x = 1; }\n",
        "```\nthen some words that wrap over the row's end ",
        "and more\n\n```python\ndef f():\n    return 'a rather long string that is cut' # c\n",
        "```\n",
        "- last",
        " words",
    ];
    let (mut scene, mut cache) = (Scene::default(), LineCache::default());
    for piece in pieces {
        scene.apply(&View::Text {
            agent: AgentId::MAIN,
            text: piece.into(),
        });
        for job in scene.colour_jobs() {
            let painted = job.want.paint(None);
            scene.coloured(&job, painted);
        }
        for (index, block) in scene.blocks.iter().enumerate() {
            let grown = cache.rows(index, block, room).to_vec();
            let whole = LineCache::default().rows(index, block, room).to_vec();
            assert_eq!(grown, whole, "{piece:?}");
        }
    }
}

/// What one token of a streamed answer costs the input thread does not grow
/// with the answer (#1457): a long fence that is not coloured before long ones
/// that are, a very long answer, and many small fences.
#[test]
fn a_token_costs_no_more_in_a_long_answer() {
    use crate::{cache::LineCache, colour::work::taken, scene::Scene};
    use writfold_harness::{event::View, id::AgentId};
    let room = crate::layout::Room {
        draw: crate::markdown::Draw::Full,
        width: 100,
        measure: |_| 1,
    };
    let rust: String = (0..100).map(|n| format!("let v_{n} = {n};\n")).collect();
    let fence = |body: &str, name: &str| format!("```{name}\n{body}```\n\ntext\n\n");
    let log = fence(&"a log line\n".repeat(3_000), "text");
    for (name, long) in [
        (
            "uncoloured before coloured",
            log + &fence(&rust, "rust").repeat(30),
        ),
        ("very long", fence(&rust, "rust").repeat(300)),
        (
            "many small fences",
            fence("let a = 1;\n", "rust").repeat(1_500),
        ),
    ] {
        let (mut scene, mut cache) = (Scene::default(), LineCache::default());
        let mut token = |scene: &mut Scene, text: &str| {
            scene.apply(&View::Text {
                agent: AgentId::MAIN,
                text: text.into(),
            });
            taken();
            for job in scene.colour_jobs() {
                let painted = job.want.paint(None);
                scene.coloured(&job, painted);
            }
            for (index, block) in scene.blocks.iter().enumerate() {
                cache.rows(index, block, room);
            }
            taken()
        };
        token(&mut scene, &long);
        let words = (0..50).map(|_| token(&mut scene, "word ")).max();
        assert!(words > Some(0), "{name}: nothing was counted");
        assert!(
            words < Some(500),
            "{name}: a word looked at {words:?} bytes"
        );
        token(&mut scene, "\n\n```rust\n");
        let lines = (0..50).map(|_| token(&mut scene, "let b = 2;\n")).max();
        let closing = token(&mut scene, "```\n");
        // A line of an open fence costs that fence, and closing it too.
        assert!(
            lines < Some(4_000),
            "{name}: a line looked at {lines:?} bytes"
        );
        assert!(closing < 4_000, "{name}: closing looked at {closing} bytes");
    }
}

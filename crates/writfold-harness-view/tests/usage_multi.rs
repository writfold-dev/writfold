//! Multi-provider `/usage` screen (#1126) and status-line child-provider
//! warning tests against golden frames at 100, 80, and 60 columns.
//! `WRITFOLD_BLESS=1 cargo test -p writfold-harness-view --test usage_multi`
//! rewrites the golden file.
use std::collections::BTreeMap;
use std::path::PathBuf;
use writfold_harness::event::{Resets, Window};
use writfold_harness_view::{
    cells::{self as cell_ops, Draw, Room},
    line::Tone,
    scene::Scene,
    status::{self, Fields, Held, Share},
    tape::cells,
    usage::{self, About, ByModel, Cells, Day, Past, ProviderLeft, Reading, Record, Tab},
};

const TODAY: i64 = 20_810;
const NOW: u64 = 1_798_034_400; // 2026-12-23 14:00:00 UTC

fn room(width: usize) -> Room {
    Room {
        width,
        measure: cells,
        draw: Draw::Full,
    }
}

fn sample_past() -> Past {
    let mut days = BTreeMap::new();
    days.insert(
        TODAY,
        Day {
            tokens: 1_250_000,
            requests: 42,
        },
    );
    let models = vec![
        ByModel {
            provider: "openai".into(),
            name: "gpt-6.3-astra".into(),
            requests: 20,
            days: 10,
            input: 400_000,
            cached: 300_000,
            output: 25_000,
        },
        ByModel {
            provider: "openai".into(),
            name: "gpt-6.2-sol".into(),
            requests: 8,
            days: 4,
            input: 120_000,
            cached: 80_000,
            output: 9_000,
        },
        ByModel {
            provider: "kimi".into(),
            name: "k3.1-pro".into(),
            requests: 14,
            days: 6,
            input: 310_000,
            cached: 0,
            output: 18_000,
        },
        ByModel {
            provider: "zai".into(),
            name: "glm-5.4".into(),
            requests: 5,
            days: 2,
            input: 90_000,
            cached: 40_000,
            output: 6_000,
        },
    ];
    Past {
        today: TODAY,
        days,
        first: Some(TODAY - 14),
        models,
        unreported: 0,
        torn: 0,
        kept: "~/.local/state/writfold/usage".into(),
        stated: BTreeMap::new(),
        today_providers: vec![("OpenAI".into(), 28), ("Kimi Code".into(), 14)],
    }
}

fn sample_providers() -> Vec<ProviderLeft> {
    vec![
        ProviderLeft {
            name: "OpenAI".into(),
            sign_in: "Using ChatGPT plan".into(),
            plan: Some("Plus".into()),
            source: Some("as Codex answered · 13:58 (undocumented)".into()),
            short_source: Some("Codex · 13:58".into()),
            windows: vec![
                Window {
                    name: "5 hours".into(),
                    length: Some(18_000),
                    used: Some(2_600),
                    left: None,
                    resets: Some(Resets::At(NOW + 9_000)),
                },
                Window {
                    name: "weekly".into(),
                    length: Some(604_800),
                    used: Some(6_200),
                    left: None,
                    resets: Some(Resets::At(NOW + 259_200)),
                },
            ],
            at: NOW - 120,
            ..ProviderLeft::default()
        },
        ProviderLeft {
            name: "Kimi Code".into(),
            sign_in: "API key".into(),
            plan: None,
            source: Some("from response headers · 13:59".into()),
            short_source: Some("headers · 13:59".into()),
            windows: vec![Window {
                name: "5 hours".into(),
                length: Some(18_000),
                used: Some(9_400),
                left: None,
                resets: Some(Resets::At(NOW + 3_600)),
            }],
            at: NOW - 60,
            ..ProviderLeft::default()
        },
        ProviderLeft {
            name: "Z.ai (GLM)".into(),
            sign_in: "API key".into(),
            plan: None,
            empty: vec![(
                Tone::Dim,
                "does not publish remaining quota · https://docs.z.ai/devpack/notice/api-key-management".into(),
            )],
            ..ProviderLeft::default()
        },
    ]
}

fn three_provider_about() -> About {
    About {
        provider: "OpenAI",
        model: Some("openai/gpt-6.3-astra".into()),
        window: Some(1_050_000),
        cut_at: 250_000,
        sign_in: None,
        codex: None,
        providers: sample_providers(),
        today_providers: vec![("OpenAI".into(), 28), ("Kimi Code".into(), 14)],
        refused: None,
        unrecorded: None,
        record: Record::Read(sample_past()),
        cells: Cells::Tones,
        now: NOW,
        zone: 0,
        key_page: None,
    }
}

#[test]
fn multi_provider_usage_golden_at_100_80_and_60_columns() -> Result<(), String> {
    let scene = Scene::default();
    let about = three_provider_about();
    let mut rendered = String::new();
    for width in [100, 80, 60] {
        rendered.push_str(&format!("=== overview width {width} ===\n"));
        let rows = usage::body(Tab::Overview, &scene, &about, room(width));
        let mut block_text = String::new();
        for line in &rows {
            assert!(
                cell_ops::cells(&line.text, cells) <= width,
                "overview width {width} overflowed: {:?}",
                line.text
            );
            block_text.push_str(line.text.trim_end());
            block_text.push('\n');
        }
        // Even at 60 columns, every provider keeps its heading and tightest window.
        assert!(block_text.contains("OpenAI"), "w={width}: {block_text}");
        assert!(block_text.contains("Kimi Code"), "w={width}: {block_text}");
        assert!(block_text.contains("Z.ai (GLM)"), "w={width}: {block_text}");
        assert!(block_text.contains("38%"), "w={width}: {block_text}");
        assert!(block_text.contains("6%"), "w={width}: {block_text}");
        rendered.push_str(&block_text);
    }
    rendered.push_str("=== models width 100 ===\n");
    let model_rows = usage::body(Tab::Models, &scene, &about, room(100));
    let mut models_text = String::new();
    for line in &model_rows {
        assert!(
            cell_ops::cells(&line.text, cells) <= 100,
            "models overflow: {:?}",
            line.text
        );
        models_text.push_str(line.text.trim_end());
        models_text.push('\n');
    }
    assert!(
        models_text.contains("openai/gpt-6.3-astra"),
        "{models_text}"
    );
    assert!(models_text.contains("kimi/k3.1-pro"), "{models_text}");
    assert!(models_text.contains("zai/glm-5.4"), "{models_text}");
    rendered.push_str(&models_text);

    // Full screen check at 100 cols.
    let screen = usage::screen(&Reading::default(), &scene, &about, room(100), 30, None);
    assert_eq!(screen.len(), 30);

    let golden =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_usage/multi_provider.txt");
    if std::env::var_os("WRITFOLD_BLESS").is_some() {
        if let Some(parent) = golden.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&golden, &rendered).map_err(|e| e.to_string())?;
        return Ok(());
    }
    let expected =
        std::fs::read_to_string(&golden).map_err(|e| format!("read {}: {e}", golden.display()))?;
    assert_eq!(rendered, expected, "run WRITFOLD_BLESS=1 to update");
    Ok(())
}

#[test]
fn models_tab_provider_totals_equal_exact_sums_of_their_models() -> Result<(), String> {
    let about = three_provider_about();
    let Record::Read(past) = &about.record else {
        return Err("expected Record::Read".into());
    };
    let totals = usage::provider_totals(past);
    assert_eq!(totals.len(), 3);
    for (prov, sum) in &totals {
        let mut req = 0_u64;
        let mut inp = 0_u64;
        let mut cac = 0_u64;
        let mut out = 0_u64;
        for m in past.models.iter().filter(|m| m.provider_key() == prov) {
            req += m.requests;
            inp += m.input;
            cac += m.cached;
            out += m.output;
        }
        assert_eq!(sum.requests, req, "{prov} requests");
        assert_eq!(sum.input, inp, "{prov} input");
        assert_eq!(sum.cached, cac, "{prov} cached");
        assert_eq!(sum.output, out, "{prov} output");
    }
    Ok(())
}

#[test]
fn status_line_preserves_child_provider_amber_warning_at_100_80_and_60_columns() {
    let fields = Fields {
        model: Some("openai/gpt-6.3-astra".into()),
        plan: Some(Share {
            label: "kimi 5 h".into(),
            left: 6,
            instead: None,
            alone: false,
        }),
        ..Fields::default()
    };
    for width in [100, 80, 60] {
        let lines = status::lines(
            &fields,
            Held::Prompt {
                working: true,
                rows: false,
            },
            None,
            room(width),
            24,
        );
        let text: String = lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            text.contains("kimi 5 h") && text.contains("6%"),
            "width {width}: {text}"
        );
    }
}

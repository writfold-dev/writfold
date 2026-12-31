//! Multi-provider grouped `/model` list (#1124) and cross-provider consent
//! boxes (#1124, #1125) against golden frames and key-state invariants.
//! `WRITFOLD_BLESS=1 cargo test -p writfold-harness-view --test models_grouped`
//! rewrites the golden file.
use std::path::PathBuf;
use writfold_harness::event::Answer;
use writfold_harness::{
    detail::{Detail, SendProvider},
    event::{ModelChoice, View},
    id::{AgentId, CallId, RequestId},
    tool::picture::Takes,
};
use writfold_harness_view::{
    cells::{self as cell_ops, Draw, Room},
    decide,
    list::Key as ListKey,
    models::{Efforts, Known, Models, ProviderGroup, WORD},
    open_box::{SendProviderAnswer, SendProviderBox},
    scene::Scene,
    slash::{self, Did, Key as SlashKey, Known as SlashKnown, Menu},
    tape::cells,
};

fn room(width: usize) -> Room {
    Room {
        width,
        measure: cells,
        draw: Draw::Full,
    }
}

fn sample_groups() -> Vec<ProviderGroup> {
    vec![
        ProviderGroup {
            id: "openai".into(),
            name: "OpenAI".into(),
            signed_in: true,
            sign_in: "ChatGPT plan".into(),
            left: Some("weekly 38% left".into()),
        },
        ProviderGroup {
            id: "kimi".into(),
            name: "Kimi Code".into(),
            signed_in: true,
            sign_in: "API key".into(),
            left: Some("5 h 74% left".into()),
        },
        ProviderGroup {
            id: "zai".into(),
            name: "Z.ai (GLM)".into(),
            signed_in: true,
            sign_in: "API key".into(),
            left: None,
        },
        ProviderGroup {
            id: "other".into(),
            name: "Other Cloud".into(),
            signed_in: false,
            sign_in: String::new(),
            left: None,
        },
    ]
}

fn sample_models() -> Vec<Known> {
    vec![
        Known {
            id: "gpt-6.3-astra".into(),
            provider: "openai".into(),
            window: Some(1_050_000),
            efforts: Efforts::Takes(&["low", "medium", "high", "xhigh", "max"]),
            images: Takes::Yes,
            image_tokens: Some(4_096),
            tools: true,
            cache: true,
            note: Some("flagship".into()),
        },
        Known {
            id: "gpt-6.2-sol".into(),
            provider: "openai".into(),
            window: Some(1_050_000),
            efforts: Efforts::Takes(&["low", "medium", "high", "xhigh", "max"]),
            images: Takes::Yes,
            image_tokens: Some(4_096),
            tools: true,
            cache: true,
            note: None,
        },
        Known {
            id: "k3.1-pro".into(),
            provider: "kimi".into(),
            window: Some(256_000),
            efforts: Efforts::Takes(&["low", "medium", "high"]),
            images: Takes::Yes,
            image_tokens: Some(4_096),
            tools: true,
            cache: false,
            note: None,
        },
        Known {
            id: "k3.2-flash".into(),
            provider: "kimi".into(),
            window: Some(256_000),
            efforts: Efforts::Takes(&[]),
            images: Takes::Unstated,
            image_tokens: None,
            tools: true,
            cache: false,
            note: None,
        },
        Known {
            id: "glm-5.4".into(),
            provider: "zai".into(),
            window: Some(128_000),
            efforts: Efforts::Takes(&["none", "high"]),
            images: Takes::Yes,
            image_tokens: Some(4_096),
            tools: true,
            cache: true,
            note: None,
        },
    ]
}

fn three_signed_one_unsigned() -> Models {
    Models {
        header: "models · enter uses it from the next request · esc closes".into(),
        all: sample_models(),
        groups: sample_groups(),
        whole: false,
        used: ModelChoice {
            id: "openai/gpt-6.3-astra".into(),
            effort: Some("high".into()),
        },
        allowed: vec!["kimi/k3.1-pro".into()],
        removed: Vec::new(),
        starts: Default::default(),
        own: Default::default(),
    }
}

fn render_width(models: &Models, menu: &Menu, width: usize) -> String {
    let known = SlashKnown {
        approvals: &[],
        models,
        sessions: &Default::default(),
        drafts: &Default::default(),
        declared: &Default::default(),
        loaded: &Default::default(),
    };
    let (header, rows) = slash::rows(WORD, known);
    let screen = menu.screen(models, (&header, &rows), None, room(width), (40, 0));
    assert!(!screen.short, "width {width} should not be short");
    let mut out = format!("=== width {width} ===\n");
    for line in &screen.lines {
        assert!(
            cell_ops::cells(&line.text, cells) <= width,
            "width {width} overflowed: {:?}",
            line.text
        );
        out.push_str(line.text.trim_end());
        out.push('\n');
    }
    out
}

#[test]
fn grouped_models_golden_at_100_80_and_60_columns() -> Result<(), String> {
    let models = three_signed_one_unsigned();
    let menu = Menu::default();
    let mut rendered = String::new();
    for width in [100, 80, 60] {
        rendered.push_str(&render_width(&models, &menu, width));
    }
    assert!(rendered.contains("weekly 38% left"), "{rendered}");
    assert!(rendered.contains("5 h 74% left"), "{rendered}");
    assert!(rendered.contains("left: not stated"), "{rendered}");
    assert!(rendered.contains("[high]"), "{rendered}");
    assert!(rendered.contains("children"), "{rendered}");
    assert!(rendered.contains("not signed in"), "{rendered}");

    let golden = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_models/grouped.txt");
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
fn inline_effort_arrows_commit_in_one_enter_and_unsigned_row_opens_login() -> Result<(), String> {
    let models = three_signed_one_unsigned();
    let known = SlashKnown {
        approvals: &[],
        models: &models,
        sessions: &Default::default(),
        drafts: &Default::default(),
        declared: &Default::default(),
        loaded: &Default::default(),
    };
    let (_, rows) = slash::rows(WORD, known);
    assert_eq!(rows.len(), 6, "5 models + 1 unsigned provider");
    let mut menu = Menu::default();
    // Move down to kimi/k3.1-pro (index 2).
    for _ in 0..2 {
        let cur = menu.on(&rows).ok_or("expected focused row")?;
        let lv = writfold_harness_view::effort::levels(&models, cur);
        menu.model_key(SlashKey::List(ListKey::Down), WORD, &rows, &lv);
    }
    // Move effort right with → and press Enter: commits model + effort together.
    let line = menu.on(&rows).ok_or("expected focused row")?;
    let levels = writfold_harness_view::effort::levels(&models, line);
    let words: Vec<&str> = levels.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(words, vec!["low", "medium", "high"]);
    menu.model_key(SlashKey::Higher, WORD, &rows, &levels);
    let did = menu.model_key(SlashKey::List(ListKey::Enter), WORD, &rows, &levels);
    assert_eq!(
        did,
        Some(Did::Run("/model kimi/k3.1-pro medium".to_owned()))
    );

    // Move down to the unsigned provider row at the end: Enter opens /login <provider>.
    let mut menu2 = Menu::default();
    for _ in 0..5 {
        menu2.model_key(SlashKey::List(ListKey::Down), WORD, &rows, &[]);
    }
    let unsigned_line = menu2.on(&rows).ok_or("expected unsigned row")?;
    assert!(
        writfold_harness_view::effort::levels(&models, unsigned_line).is_empty(),
        "unsigned provider has no efforts"
    );
    let did_login = menu2.model_key(SlashKey::List(ListKey::Enter), WORD, &rows, &[]);
    assert_eq!(did_login, Some(Did::Run("/login other".to_owned())));
    Ok(())
}

#[test]
fn typing_filters_over_provider_slash_id() {
    let models = three_signed_one_unsigned();
    let known = SlashKnown {
        approvals: &[],
        models: &models,
        sessions: &Default::default(),
        drafts: &Default::default(),
        declared: &Default::default(),
        loaded: &Default::default(),
    };
    let (_, rows) = slash::rows("/model kimi/k3.1", known);
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].id, "/model kimi/k3.1-pro");
}

#[test]
fn send_provider_consent_box_starts_on_no_and_offers_session_or_project() {
    let mut boxed = SendProviderBox::new("Kimi Code".into(), "kimi/k3.1-pro".into());
    let painted = boxed.paint(room(80), true);
    let text: String = painted
        .lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("Send this session to Kimi Code?"), "{text}");
    assert!(text.contains("kimi/k3.1-pro"), "{text}");
    assert!(text.contains("Yes, for this session"), "{text}");
    assert!(text.contains("Yes, for this project"), "{text}");
    assert_eq!(boxed.key(&decide::Key::Enter), Some(SendProviderAnswer::No));
    assert_eq!(boxed.key(&decide::Key::Esc), Some(SendProviderAnswer::No));
    // Stray letter blocks Enter until arrow moves focus.
    assert_eq!(boxed.key(&decide::Key::Char('y')), None);
    assert_eq!(boxed.key(&decide::Key::Enter), None);
    assert_eq!(boxed.key(&decide::Key::Up), None);
    assert_eq!(
        boxed.key(&decide::Key::Enter),
        Some(SendProviderAnswer::Project)
    );
    assert_eq!(boxed.key(&decide::Key::Up), None);
    assert_eq!(
        boxed.key(&decide::Key::Enter),
        Some(SendProviderAnswer::Session)
    );
}

#[test]
fn child_cross_provider_approval_box_draws_exact_shape_and_starts_on_no() {
    let mut scene = Scene::default();
    let mut detail = Detail {
        does: "send content of this project to Kimi Code".into(),
        asks: vec![
            "Kimi Code would receive what this child reads: files of this project, command output, its task.".into(),
        ],
        without: "the child does not start, and nothing is sent to Kimi Code".into(),
        ..Detail::default()
    };
    detail.work_meta.send_provider = Some(SendProvider {
        id: "kimi".into(),
        name: "Kimi Code".into(),
        model: "kimi/k3.1-pro".into(),
        child: "reviewer".into(),
    });
    detail.asks.shrink_to_fit();
    scene.apply(&View::Asked {
        agent: AgentId::MAIN,
        request: RequestId(1),
        call: CallId(1),
        tool: "spawn".into(),
        subject: "reviewer".into(),
        argv: None,
        place: 0,
        question: None,
        detail: Box::new(detail),
    });
    let mut boxed = decide::Box::new(&scene.asks, false);
    boxed.arm(true);
    boxed.tick(2_000, true);
    boxed.laid(&scene.asks, room(100));
    let painted = boxed.paint(&scene.asks, &|_| "main".into(), room(100));
    let text: String = painted
        .lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        text.contains(
            "Kimi Code would receive what this child reads: files of this project, command output,"
        ) && text.contains("its task."),
        "{text}"
    );
    assert!(text.contains("MODEL"), "{text}");
    assert!(text.contains("kimi/k3.1-pro"), "{text}");
    assert!(text.contains("for this session"), "{text}");
    assert!(text.contains("This project"), "{text}");
    // Starts on No: Enter immediately refuses!
    let replies = boxed.key(decide::Key::Enter, &scene.asks);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].answer, Answer::Refuse);
}

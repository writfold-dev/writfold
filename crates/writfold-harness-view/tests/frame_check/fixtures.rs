//! Sample fixtures for the frame_check screen walk (#1399).
use writfold_domain::plan_view::{
    Closed, Counts, Gate, How, Index, Plan, PlanView, Shape, State as GateState, Step, Template,
};
use writfold_harness::{
    engine::Engine,
    event::{Mode, ModesShown, Spent, Tree, Used, View},
    id::AgentId,
    standings::{Reach, Standing, Standings, Words},
};
use writfold_harness_view::{
    declared::{Declared as SkillsDeclared, Def},
    line::Tone,
    list::Row,
    login::{Item as LoginItem, Page as LoginPage, Provider, State as LoginState},
    models::{Efforts, Known as KnownModel},
    offer_box::{Group, Offer, Part},
    review_box::Review,
    scene::Scene,
    status::{Fields, News, Pay, Place, Share},
    usage::{About as UsageAbout, SignIn},
};

pub(super) fn status_fields() -> Fields {
    Fields {
        place: Place {
            folder: Some("~/src/harbor".into()),
            home: false,
            branch: Some("fix/timeout-default".into()),
            tree: Tree::Counted {
                changed: 2,
                ahead: 1,
                behind: 0,
            },
            folders: 0,
        },
        model: Some("gpt-6.3-astra".into()),
        effort: Some("medium".into()),
        plan: Some(Share {
            label: "weekly".into(),
            left: 38,
            instead: None,
            alone: false,
        }),
        context: Some(Share {
            label: "context".into(),
            left: 74,
            instead: None,
            alone: false,
        }),
        news: News {
            pay: Some(Pay::Plan),
            ..News::default()
        },
        mode: Mode::Open,
        network: true,
        ..Fields::default()
    }
}

pub(super) fn login_page() -> LoginPage {
    LoginPage {
        crumbs: vec!["Login".into()],
        items: vec![
            LoginItem::Provider(Provider {
                name: "Alpha".into(),
                state: LoginState::SignedIn,
                kind: "Alpha plan".into(),
                whose: "a…@example.com".into(),
                detail: vec!["12 models".into(), "checked 23 Dec 14:02".into()],
                left: Some(("weekly".into(), 38)),
            }),
            LoginItem::Gap,
            LoginItem::Text(Tone::Dim, "A key in the environment wins.".into()),
        ],
        keys: vec![
            "login · ↑↓ move · enter opens · esc back".into(),
            "login · esc back".into(),
        ],
    }
}

pub(super) fn modes_shown() -> ModesShown {
    let mut standings = Standings {
        operator: Words::default(),
        ..Standings::default()
    }
    .says(&[(Reach::Publish, Standing::Off)]);
    standings.never_outside = vec![vec!["rm".into()]];
    Engine::new().0.with_standings(standings).modes_shown()
}

fn active_plan() -> Plan {
    Plan {
        templates: vec!["feature".into()],
        word: "incomplete".into(),
        judged: true,
        steps: vec![
            Step {
                path: "feature#1/proofs".into(),
                name: "proofs".into(),
                depth: 0,
                how: How::Done {
                    closed: Closed::Passed,
                    recorded: "2026-12-28T10:00:00Z".into(),
                },
                stale: false,
                gates: vec![Gate {
                    id: "proofs".into(),
                    state: GateState::Satisfied,
                    met: true,
                    evidence: None,
                    ran: None,
                    at_close: Some(Closed::Passed),
                    covered: None,
                    delivery: None,
                    said: false,
                }],
                premises: Vec::new(),
                rounds: None,
                round: None,
                superseded: false,
                flags: Vec::new(),
                next: None,
                record: "runs/r-1/plan/done.json".into(),
            },
            Step {
                path: "feature#1/wire".into(),
                name: "wire".into(),
                depth: 0,
                how: How::Current,
                stale: false,
                gates: vec![Gate {
                    id: "unit".into(),
                    state: GateState::Open,
                    met: false,
                    evidence: None,
                    ran: None,
                    at_close: None,
                    covered: None,
                    delivery: None,
                    said: false,
                }],
                premises: Vec::new(),
                rounds: None,
                round: None,
                superseded: false,
                flags: Vec::new(),
                next: Some("writfold kb plan done".into()),
                record: String::new(),
            },
        ],
        counts: Counts {
            passed: 1,
            ..Counts::default()
        },
        notes: Vec::new(),
        invalid: Vec::new(),
    }
}

pub(super) fn plan_views() -> Vec<(&'static str, PlanView)> {
    vec![
        (
            "plan:active",
            PlanView {
                run: "r-1".into(),
                shape: Shape::Plan(Box::new(active_plan())),
                index: Index::Current,
            },
        ),
        (
            "plan:no_plan",
            PlanView {
                run: "r-1".into(),
                shape: Shape::NoPlan {
                    templates: vec![Template {
                        name: "feature".into(),
                        description: "Standard feature plan".into(),
                        steps: vec!["proofs".into(), "wire".into()],
                        source: "kb".into(),
                        file: ".writfold/plans/feature.toml".into(),
                    }],
                    unreadable: Vec::new(),
                },
                index: Index::Current,
            },
        ),
        (
            "plan:no_run",
            PlanView {
                run: String::new(),
                shape: Shape::NoRun,
                index: Index::Current,
            },
        ),
    ]
}

pub(super) fn usage() -> (Scene, UsageAbout) {
    let mut scene = Scene::default();
    scene.apply(&View::AgentAdded {
        agent: AgentId::MAIN,
        parent: None,
        name: "main".into(),
    });
    scene.apply(&View::Usage {
        agent: AgentId::MAIN,
        spent: Spent {
            requests: 12,
            answered: 12,
            failed: 0,
            granted: None,
            used: Used {
                total: None,
                input: Some(120_000),
                cached: Some(80_000),
                output: Some(6_400),
                written: None,
                after: None,
            },
        },
        context: Some(41_200),
    });
    let about = UsageAbout {
        provider: "OpenAI",
        model: Some("gpt-6.3-astra".into()),
        window: Some(1_050_000),
        cut_at: 120_000,
        sign_in: Some(SignIn::Plan {
            page: "https://chatgpt.com/settings/usage".into(),
        }),
        refused: None,
        unrecorded: None,
        record: Default::default(),
        cells: Default::default(),
        now: 0,
        zone: 0,
        key_page: None,
        codex: None,
        providers: Vec::new(),
        today_providers: Vec::new(),
    };
    (scene, about)
}

pub(super) fn offer() -> Offer {
    Offer {
        programs: vec![("cargo, rustc".into(), "~/.local/bin".into())],
        yes: "Yes, show these 2 folders".into(),
        folders: vec![Group {
            folder: "~/.local/bin".into(),
            parts: vec![Part {
                says: "lib: only these files".into(),
                names: vec!["libz.so.1".into()],
            }],
        }],
        ..Offer::default()
    }
}

pub(super) fn review() -> Review {
    Review {
        id: "3fa9c1d2e07b44aa".into(),
        question: "report: post this as a public issue?".into(),
        title: "search: a second call returns fewer rows".into(),
        body: "about: search\nkind: bug\n\n### Expected\n14 rows.\n".into(),
        notes: vec![("sends".into(), "only the title and text above".into())],
        post: Some("Yes, post this report".into()),
        ..Review::default()
    }
}

pub(super) fn model() -> KnownModel {
    KnownModel {
        id: "gpt-6.3-astra".into(),
        efforts: Efforts::Takes(&["low", "medium", "high", "xhigh"]),
        ..KnownModel::default()
    }
}

pub(super) fn skills_declared() -> SkillsDeclared {
    SkillsDeclared {
        skills: vec![Def {
            id: "release-check".into(),
            file: ".writfold/skills/release-check.md".into(),
            about: "sha256:1234".into(),
            says: "Check gates before tagging".into(),
            text: String::new(),
            off: None,
        }],
        ..SkillsDeclared::default()
    }
}

pub(super) fn list_rows() -> Vec<Row> {
    (0..10)
        .map(|i| Row {
            id: format!("cmd-{i}"),
            label: format!("/command-{i}"),
            marks: vec![(1, 4)],
            middle: "a description that can be long enough to truncate cleanly".into(),
            right: if i % 2 == 0 {
                "active".into()
            } else {
                String::new()
            },
            off: (i == 3).then(|| "unavailable here".into()),
        })
        .collect()
}

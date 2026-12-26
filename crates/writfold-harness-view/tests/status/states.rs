//! The states of the status line (#1380), as `docs/design/statusline.md`
//! draws them: the fields, who has the keys and a stop's question.
use writfold_harness::event::{Mode, Tree};
use writfold_harness_view::{
    decide::Deciding,
    status::{Copying, Fields, Held, News, OpenRows, Pay, Picked, Place, Share},
};

pub struct State {
    pub name: &'static str,
    pub fields: Fields,
    pub held: Held,
    pub asked: Option<&'static str>,
}

pub fn counted(changed: u64, ahead: u64, behind: u64) -> Tree {
    Tree::Counted {
        changed,
        ahead,
        behind,
    }
}

pub fn share(label: &str, left: u8) -> Share {
    Share {
        label: label.to_owned(),
        left,
        instead: match (label, left) {
            ("context", 0) => Some("a cut is due".to_owned()),
            (_, 0) => Some("until Sat 14:00".to_owned()),
            _ => None,
        },
        alone: false,
    }
}

pub fn at(folder: &str, branch: Option<&str>, tree: Tree) -> Place {
    Place {
        folder: Some(folder.to_owned()),
        home: folder == "~",
        branch: branch.map(str::to_owned),
        tree,
        folders: 0,
    }
}

/// The session of the pictures.
pub fn base() -> Fields {
    Fields {
        place: at(
            "~/src/harbor",
            Some("fix/timeout-default"),
            counted(2, 0, 0),
        ),
        model: Some("gpt-6.3-astra".into()),
        effort: Some("medium".into()),
        plan: Some(share("weekly", 38)),
        context: Some(share("context", 74)),
        news: News {
            pay: Some(Pay::Plan),
            ..News::default()
        },
        ..Fields::default()
    }
}

pub const IDLE: Held = Held::Prompt {
    working: false,
    rows: false,
};
pub const WORKING: Held = Held::Prompt {
    working: true,
    rows: false,
};
pub const AGENTS: Held = Held::Prompt {
    working: true,
    rows: true,
};

fn state(name: &'static str, fields: Fields, held: Held) -> State {
    State {
        name,
        fields,
        held,
        asked: None,
    }
}

fn news(news: impl FnOnce(&mut News)) -> Fields {
    let mut fields = base();
    news(&mut fields.news);
    fields
}

fn with(change: impl FnOnce(&mut Fields)) -> Fields {
    let mut fields = base();
    change(&mut fields);
    fields
}

fn modes() -> Vec<State> {
    let mode = |name, mode, network| {
        let fields = with(|f| {
            f.mode = mode;
            f.network = network;
        });
        state(name, fields, IDLE)
    };
    vec![
        mode("confirm", Mode::Confirm, false),
        mode("flow", Mode::Flow, false),
        mode("network", Mode::Flow, true),
        mode("open", Mode::Open, false),
    ]
}

fn shares() -> Vec<State> {
    let low = |name, plan: u8, context: u8| {
        let fields = with(|f| {
            f.plan = Some(share("weekly", plan));
            f.context = Some(share("context", context));
        });
        state(name, fields, IDLE)
    };
    vec![
        low("plan_low", 12, 74),
        low("plan_last", 4, 74),
        low("context_low", 38, 14),
        low("used_up", 0, 0),
        // A turn at work with the context at its limit (#1589).
        state(
            "cut_waits",
            with(|f| {
                f.context = Some(Share {
                    instead: Some("cut at the turn's end".into()),
                    alone: true,
                    ..share("context", 0)
                });
            }),
            WORKING,
        ),
        state(
            "five_hours",
            with(|f| f.plan = Some(share("5 hours", 9))),
            IDLE,
        ),
        state("unanswered", with(|f| f.context = None), IDLE),
        state(
            "own_known",
            with(|f| {
                f.effort = None;
                f.own = Some("medium".into());
            }),
            IDLE,
        ),
        state("own_unknown", with(|f| f.effort = None), IDLE),
        state(
            "api_key",
            with(|f| {
                f.plan = None;
                f.news.pay = Some(Pay::Key);
            }),
            IDLE,
        ),
    ]
}

fn told() -> Vec<State> {
    let picked = Picked {
        lines: 3,
        characters: 80,
    };
    let opened = OpenRows {
        from: 1,
        end: 10,
        total: 10,
        following: true,
    };
    let paths = Held::Paths {
        count: 2,
        working: true,
    };
    vec![
        state("exit", news(|n| n.exit = true), IDLE),
        state(
            "selecting",
            news(|n| n.copy = Some(Copying::Selecting(picked))),
            IDLE,
        ),
        state(
            "copied",
            news(|n| n.copy = Some(Copying::Copied(picked, "xsel"))),
            IDLE,
        ),
        state(
            "copy_failed",
            news(|n| n.copy = Some(Copying::Failed("no clipboard program".into()))),
            IDLE,
        ),
        state("paths", news(|n| n.paths = 2), paths),
        state("owes", news(|n| n.owes = true), IDLE),
        state("uncertain", news(|n| n.uncertain = 2), IDLE),
        state(
            "owes_uncertain",
            news(|n| {
                n.owes = true;
                n.uncertain = 2;
            }),
            IDLE,
        ),
        state("opened", news(|n| n.opened = Some(opened)), Held::Open),
    ]
}

fn keyed() -> Vec<State> {
    let held = |name, held| state(name, base(), held);
    vec![
        held("list", Held::List),
        held("mail", Held::Mail),
        held("commands", Held::Menu),
        held("files", Held::Files { folder: false }),
        held("rewind", Held::Rewind),
        held("decide", Held::Decide(Deciding::ALL)),
        State {
            asked: Some("Stop tester?"),
            ..held("stop", Held::Confirm)
        },
    ]
}

fn placed() -> Vec<State> {
    let place = |name, place| state(name, with(|f| f.place = place), IDLE);
    let long = at(
        "~/work/platform/services/harbor-gateway/crates/client",
        Some("feature/retry-budget-per-upstream-host"),
        counted(14, 2, 1),
    );
    let clean = counted(0, 0, 0);
    vec![
        place("place_long", long),
        place(
            "place_folders",
            Place {
                folders: 2,
                ..at("~/src/harbor", Some("main"), counted(7, 2, 1))
            },
        ),
        place(
            "place_detached",
            at("~/src/harbor", Some("detached at 4f2a91c"), clean),
        ),
        place(
            "place_uncounted",
            at("~/src/monolith", Some("main"), Tree::Uncounted),
        ),
        place(
            "place_asked",
            at("~/src/harbor", Some("main"), Tree::Unknown),
        ),
        place("place_no_repository", at("~/notes", None, Tree::Unknown)),
        place("place_home", at("~", None, Tree::Unknown)),
    ]
}

/// Every state that has a golden file.
pub fn all() -> Vec<State> {
    let mut out = vec![
        state("idle", base(), IDLE),
        state("working", base(), WORKING),
        state("agents", base(), AGENTS),
    ];
    for more in [modes(), shares(), told(), keyed(), placed()] {
        out.extend(more);
    }
    out
}

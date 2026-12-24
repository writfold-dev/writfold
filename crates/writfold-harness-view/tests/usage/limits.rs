//! The golden frames of the Limits section (#881).
use super::{MAIN, about, page, past, scene};
use writfold_harness::{
    event::{Resets, Stated, View, Window},
    id::AgentId,
};
use writfold_harness_view::{
    scene::Scene,
    usage::{
        About, FromCodex, Record, SignIn,
        asked::{Account, Answer, Asked, Credits, Saved},
    },
};

const ASKED: u64 = 1_797_948_120;

fn window(name: &str, length: Option<u64>) -> Window {
    Window {
        name: name.into(),
        length,
        ..Window::default()
    }
}

/// An API key's two windows.
fn key_windows() -> Vec<Window> {
    let counted = |name, left, after, said: &str| Window {
        left: Some(left),
        resets: Some(Resets::After(after, said.into())),
        ..window(name, None)
    };
    vec![
        counted("requests", (9_412, 10_000), 1, "1s"),
        counted("tokens", (840_000, 2_000_000), 360, "6m0s"),
    ]
}

/// Two windows with a share and a time.
fn shared_windows() -> Vec<Window> {
    let shared = |name, length, used, at| Window {
        used: Some(used),
        resets: Some(Resets::At(at)),
        ..window(name, Some(length))
    };
    vec![
        shared("primary", 18_000, 6_200, 1_797_961_200),
        shared("secondary", 604_800, 1_800, 1_798_362_000),
    ]
}

/// A session after request 18 of main stated `windows`.
fn told(windows: Vec<Window>) -> Scene {
    let mut scene = scene(&[MAIN]);
    scene.apply(&View::Limits {
        agent: AgentId::MAIN,
        request: 18,
        stated: Stated { at: ASKED, windows },
    });
    scene
}

pub(super) fn frames() -> Vec<(&'static str, String)> {
    let asked = |about: About| About {
        now: ASKED,
        record: Record::Read(past(3)),
        ..about
    };
    let plan = asked(about());
    let key = asked(About {
        sign_in: Some(SignIn::Key),
        ..about()
    });
    let refused = asked(About {
        refused: Some((
            "main".into(),
            19,
            "your ChatGPT plan's limit, or the one set for Writfold, is reached".into(),
        )),
        ..about()
    });
    // A day later the five hours are over and the week is not.
    let later = About {
        now: ASKED + 86_400,
        ..key.clone()
    };
    let mut held = past(3);
    held.stated.insert(
        "key".into(),
        Stated {
            at: 1_797_891_000,
            windows: shared_windows(),
        },
    );
    let earlier = About {
        record: Record::Read(held),
        ..key.clone()
    };
    let three = |scene: &Scene, about: &About| {
        [
            page(scene, about, (100, 22, false), &[]),
            page(scene, about, (60, 22, false), &[]),
            page(scene, about, (100, 22, true), &[]),
            page(scene, about, (90, 14, false), &[]),
            page(scene, about, (40, 22, false), &[]),
        ]
        .concat()
    };
    vec![
        ("limits_key", three(&told(key_windows()), &key)),
        ("limits_none", three(&scene(&[MAIN]), &plan)),
        ("limits_refused", three(&scene(&[MAIN]), &refused)),
        ("limits_ended", three(&told(shared_windows()), &later)),
        ("limits_earlier", three(&Scene::default(), &earlier)),
    ]
    .into_iter()
    .chain(codex_frames())
    .collect()
}

/// A plan window as Codex states it: `used` in percent.
fn stated(length: u64, used: u32, at: u64) -> Window {
    Window {
        used: Some(used * 100),
        resets: Some(Resets::At(at)),
        ..window("primary", Some(length))
    }
}

/// The section on a plan, with what asking Codex came to.
fn codex(answer: Option<Answer>, own: &str) -> About {
    About {
        now: ASKED,
        record: Record::Read(past(3)),
        codex: Some(FromCodex {
            stated: match &answer {
                Some(Answer::Stated(said)) => Some((ASKED, said.clone())),
                _ => None,
            },
            asking: answer.is_none(),
            answer: answer.map(|answer| (ASKED, answer)),
            own: Some(Account(own.into())),
        }),
        ..about()
    }
}

fn answered(weekly: u32) -> Answer {
    Answer::Stated(Box::new(Asked {
        plan: Some("pro".into()),
        account: Some(Account("bea@example.com".into())),
        // As Codex orders them: the five hours first.
        windows: vec![
            stated(18_000, 18, ASKED + 12_600),
            stated(604_800, weekly, ASKED + 259_200),
        ],
        more: vec![("Spark".into(), stated(604_800, 5, ASKED + 259_200))],
        saved: Some(Saved {
            count: 2,
            first_expires: Some(ASKED + 950_400),
        }),
        credits: Some(Credits::Balance("12.50".into())),
    }))
}

fn codex_frames() -> Vec<(&'static str, String)> {
    let scene = Scene::default();
    let at = |about: &About, size: (usize, usize, bool)| page(&scene, about, size, &[]);
    // A later question failed: the numbers of ten minutes ago stay.
    let failed = {
        let mut about = codex(Some(answered(62)), "bea@example.com");
        if let Some(codex) = &mut about.codex {
            codex.answer = Some((
                ASKED + 600,
                Answer::Silent {
                    version: Some("0.174.0".into()),
                    why: "no answer in 5 s".into(),
                },
            ));
        }
        about.now = ASKED + 600;
        about
    };
    let widths = |about: &About| {
        [
            at(about, (100, 18, false)),
            at(about, (80, 18, false)),
            at(about, (60, 18, false)),
            at(about, (100, 18, true)),
        ]
        .concat()
    };
    let own = "bea@example.com";
    let silent = Answer::Silent {
        version: Some("0.174.0".into()),
        why: "no answer in 5 s".into(),
    };
    let without = [
        Some(Answer::NotInstalled),
        Some(Answer::Inside),
        Some(Answer::SignedOut),
        Some(silent),
        None,
    ];
    // A saved reset that expires within the week says its time (#1146).
    let soon = |count, after, windows: Vec<Window>| {
        let Answer::Stated(mut said) = answered(62) else {
            return String::new();
        };
        said.saved = Some(Saved {
            count,
            first_expires: Some(ASKED + after),
        });
        if !windows.is_empty() {
            said.windows = windows;
            said.more = Vec::new();
        }
        widths(&codex(Some(Answer::Stated(said)), own))
    };
    // Some plans have the week alone, and Codex sends it as `primary`.
    let week = vec![stated(604_800, 62, ASKED + 259_200)];
    vec![
        ("codex_reset_soon", soon(2, 172_800, Vec::new())),
        ("codex_weekly_alone", soon(1, 3_600, week)),
        ("codex_stated", widths(&codex(Some(answered(62)), own))),
        ("codex_failed_since", widths(&failed)),
        ("codex_used_up", widths(&codex(Some(answered(100)), own))),
        (
            "codex_other_account",
            widths(&codex(Some(answered(88)), "ada@example.com")),
        ),
        (
            "codex_without",
            without
                .into_iter()
                .flat_map(|answer| {
                    let about = codex(answer, own);
                    [at(&about, (80, 14, false)), at(&about, (60, 14, false))]
                })
                .collect(),
        ),
    ]
}

//! The golden frames of the Limits section (#881).
use super::{MAIN, about, page, past, scene};
use writfold_harness::{
    event::{Resets, Stated, View, Window},
    id::AgentId,
};
use writfold_harness_view::{
    scene::Scene,
    usage::{About, Record, SignIn},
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

/// Two windows as a plan could state them, with a share and a time.
fn plan_windows() -> Vec<Window> {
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
        ..plan.clone()
    };
    let mut held = past(3);
    held.stated.insert(
        "plan".into(),
        Stated {
            at: 1_797_891_000,
            windows: plan_windows(),
        },
    );
    let earlier = About {
        record: Record::Read(held),
        ..plan.clone()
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
        ("limits_plan", three(&told(plan_windows()), &plan)),
        ("limits_none", three(&scene(&[MAIN]), &plan)),
        ("limits_refused", three(&scene(&[MAIN]), &refused)),
        ("limits_ended", three(&told(plan_windows()), &later)),
        ("limits_earlier", three(&Scene::default(), &earlier)),
    ]
}

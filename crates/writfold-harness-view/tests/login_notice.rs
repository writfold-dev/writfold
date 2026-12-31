//! Golden frames of the mandatory plan-policy notice screen (#1123) at 100,
//! 80, and 60 columns, starting on `Not now`.
use std::path::PathBuf;
use writfold_harness_view::{
    cells::{Draw, Room},
    line::Tone,
    login::{self, Item, Page},
    tape::cells,
};

fn frame(page: &Page, focus: usize, width: usize) -> String {
    let mut out = format!("######## {width}\n");
    let room = Room {
        width,
        measure: cells,
        draw: Draw::Full,
    };
    let laid = login::screen(page, focus, room, 24);
    for line in &laid.rows {
        out.push_str(line.text.trim_end());
        out.push('\n');
    }
    out
}

#[test]
fn golden_plan_policy_notice_at_100_80_and_60_columns() -> Result<(), String> {
    let page = Page {
        crumbs: ["Login", "Gamma (G)", "Gamma Coding Plan"]
            .into_iter()
            .map(str::to_owned)
            .collect(),
        items: vec![
            Item::Text(
                Tone::Plain,
                "Gamma limits the Coding Plan to the tools it lists. Writfold is not on that \
                 list, and Gamma says use in other tools may restrict the plan's benefits."
                    .into(),
            ),
            Item::Gap,
            Item::Text(Tone::Plain, "It is your account and your decision.".into()),
            Item::Gap,
            Item::Link("https://docs.gamma.invalid/devpack/usage-policy".into()),
            Item::Gap,
            Item::Choice {
                label: "Not now".into(),
                note: "nothing is changed".into(),
            },
            Item::Choice {
                label: "Use the pay-as-you-go key instead".into(),
                note: "no such limit".into(),
            },
            Item::Choice {
                label: "Use my plan key anyway".into(),
                note: "the key is asked for next".into(),
            },
        ],
        keys: vec!["login · Gamma (G) · ESC not now · ENTER choose · ↑↓ move".into()],
    };
    let got = [100, 80, 60].map(|w| frame(&page, 0, w)).concat();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden_login/notice.txt");
    let want = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    assert_eq!(got, want);
    Ok(())
}

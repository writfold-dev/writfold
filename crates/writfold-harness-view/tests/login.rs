//! The `/login` screen (#1120) against golden frames, with rows made up
//! here. `WRITFOLD_BLESS=1 cargo test -p writfold-harness-view --test login`
//! rewrites them; read the frames against docs/design/providers.md before
//! committing.
use std::path::PathBuf;
use writfold_harness_view::cells::{Draw, Room};
use writfold_harness_view::{
    line::{Fill, Join, Tone},
    login::{self, Item, Page, Provider, State},
    tape::{ascii_cells, cells},
};

type TestResult = Result<(), String>;

fn room(width: usize, ascii: bool) -> Room {
    Room {
        width,
        measure: if ascii { ascii_cells } else { cells },
        draw: Draw::Full,
    }
}

fn frame(page: &Page, focus: usize, width: usize, ascii: bool) -> String {
    let how = if ascii { " ascii" } else { "" };
    let mut out = format!("######## {width}{how}\n");
    let laid = login::screen(page, focus, room(width, ascii), 24);
    for line in &laid.rows {
        let text = if ascii {
            writfold_harness_view::glyph::plain_text(&line.text)
        } else {
            line.text.clone()
        };
        out.push_str(text.trim_end());
        out.push('\n');
    }
    out
}

fn golden(name: &str, frames: &[String]) -> TestResult {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden_login")
        .join(format!("{name}.txt"));
    let got = frames.concat();
    if std::env::var_os("WRITFOLD_BLESS").is_some() {
        return std::fs::write(&path, got).map_err(|why| why.to_string());
    }
    let want = std::fs::read_to_string(&path).map_err(|why| format!("{name}: {why}"))?;
    assert_eq!(got, want, "{name}");
    Ok(())
}

fn words(all: &[&str]) -> Vec<String> {
    all.iter().map(|one| (*one).to_owned()).collect()
}

fn provider(name: &str, state: State, kind: &str, whose: &str, detail: &[&str]) -> Provider {
    Provider {
        name: name.to_owned(),
        state,
        kind: kind.to_owned(),
        whose: whose.to_owned(),
        detail: words(detail),
        left: None,
    }
}

fn list(providers: Vec<Provider>) -> Page {
    let mut items = Vec::new();
    for one in providers {
        items.extend([Item::Provider(one), Item::Gap]);
    }
    items.push(Item::Text(
        Tone::Dim,
        "A key in the environment wins over a stored sign-in.".into(),
    ));
    Page {
        crumbs: words(&["Login"]),
        items,
        keys: words(&[
            "login · ↑↓ move · enter or a click opens · x signs out · esc back",
            "login · ↑↓ move · enter or a click opens · esc back",
        ]),
    }
}

fn three() -> Page {
    let mut first = provider(
        "Alpha",
        State::SignedIn,
        "Alpha plan",
        "a…@example.com",
        &[
            "12 models",
            "checked 23 Dec 14:02",
            "the session's model is here",
        ],
    );
    first.left = Some(("weekly".to_owned(), 38));
    list(vec![
        first,
        provider(
            "Beta Code",
            State::Refused,
            "API key",
            "…7f3a",
            &[
                "it was removed or replaced at Beta",
                "enter pastes a new one",
            ],
        ),
        provider(
            "Gamma (G)",
            State::NotSignedIn,
            "",
            "",
            &["an API key, pay as you go, or a Gamma plan key"],
        ),
    ])
}

fn none() -> Page {
    let out = |name, how| provider(name, State::NotSignedIn, "", "", &[how]);
    list(vec![
        out("Alpha", "your Alpha plan, or an API key"),
        out("Beta Code", "a key from the Beta Console"),
        out(
            "Gamma (G)",
            "an API key, pay as you go, or a Gamma plan key",
        ),
    ])
}

fn later() -> Page {
    let mut second = provider(
        "Beta Code",
        State::SignedIn,
        "API key",
        "…7f3a",
        &["7 models", "checked 23 Dec 13:58"],
    );
    second.left = Some(("month".to_owned(), 9));
    list(vec![
        provider(
            "Alpha",
            State::Ended,
            "Alpha plan",
            "a…@example.com",
            &[
                "expired on 21 Dec, and Alpha did not renew it",
                "enter signs in again",
            ],
        ),
        second,
        provider(
            "Gamma (G)",
            State::Environment,
            "API key",
            "GAMMA_API_KEY",
            &[
                "set by the environment: unset it there to sign out",
                "5 models",
            ],
        ),
    ])
}

#[test]
fn golden_the_list_with_none_one_and_three_signed_in() -> TestResult {
    let one = list(vec![provider(
        "Alpha",
        State::SignedIn,
        "API key",
        "…0x9f",
        &["checked 23 Dec 14:02"],
    )]);
    for (name, page) in [
        ("none", none()),
        ("one", one),
        ("three", three()),
        ("later", later()),
    ] {
        golden(
            &format!("list_{name}"),
            &[100, 80, 60].map(|width| frame(&page, 0, width, false)),
        )?;
    }
    golden(
        "list_ascii",
        &[frame(&three(), 1, 100, true), frame(&three(), 1, 60, true)],
    )
}

fn step(crumbs: &[&str], items: Vec<Item>, keys: &str) -> Page {
    Page {
        crumbs: words(crumbs),
        items,
        keys: words(&[keys]),
    }
}

fn choice(label: &str, note: &str) -> Item {
    Item::Choice {
        label: label.to_owned(),
        note: note.to_owned(),
    }
}

fn say(tone: Tone, text: &str) -> Item {
    Item::Text(tone, text.to_owned())
}

fn key_page(typed: usize, said: &[(Tone, &str)]) -> Page {
    let mut items: Vec<Item> = said.iter().map(|(tone, text)| say(*tone, text)).collect();
    items.extend([
        Item::Gap,
        Item::Masked {
            label: "key".to_owned(),
            typed,
        },
        Item::Gap,
        say(
            Tone::Dim,
            "Kept in ~/.config/writfold/auth.json, readable only by you. Sent to api.beta.invalid \
             and nowhere else.",
        ),
    ]);
    step(
        &["Login", "Beta Code", "key"],
        items,
        "login · Beta Code · enter checks it · ctrl+u clears · esc gives up",
    )
}

#[test]
fn golden_a_pasted_key_and_the_checks_three_outcomes() -> TestResult {
    let mut typed = key_page(48, &[(Tone::Dim, "Keys are made in the Beta Console:")]);
    typed.items.insert(
        1,
        Item::Link("https://console.beta.invalid/keys".to_owned()),
    );
    let checking = step(
        &["Login", "Beta Code"],
        vec![
            say(Tone::Amber, "✻ checking with api.beta.invalid…"),
            say(
                Tone::Dim,
                "one request for its list of models; it spends nothing",
            ),
        ],
        "login · Beta Code · esc gives up",
    );
    let window = |label: &str, left, resets: Option<&str>| Item::Window {
        label: label.to_owned(),
        left,
        resets: resets.map(str::to_owned),
    };
    let works = step(
        &["Login", "Beta Code"],
        vec![
            say(Tone::Good, "✓ the key works · 7 models"),
            Item::Gap,
            Item::Models(words(&["beta/k3.1-pro", "beta/k3.2-flash", "beta/k3"]), 7),
            window("month", 91, Some("Fri 8 Jan 06:00")),
            window("5 hours", 100, None),
            Item::Gap,
            choice(
                "Back to the providers",
                "the session stays on alpha/model-1",
            ),
            choice("Choose a model", "opens /model at Beta Code"),
        ],
        "login · Beta Code · ↑↓ move · enter choose · esc back",
    );
    let refused = key_page(
        0,
        &[
            (
                Tone::Bad,
                "✗ api.beta.invalid refused the key (401). Nothing was stored.",
            ),
            (
                Tone::Warn,
                "next: paste the whole key again, or make a new one",
            ),
        ],
    );
    let silent = step(
        &["Login", "Beta Code"],
        vec![
            say(
                Tone::Warn,
                "! no answer from api.beta.invalid in 10 s. Stored, not checked.",
            ),
            say(Tone::Warn, "next: go on, and the first request will tell"),
            Item::Gap,
            choice("Back to the providers", ""),
        ],
        "login · Beta Code · enter choose · esc back",
    );
    for (name, page) in [
        ("key", typed),
        ("checking", checking),
        ("works", works),
        ("refused", refused),
        ("silent", silent),
    ] {
        golden(
            name,
            &[100, 80, 60].map(|width| frame(&page, 0, width, false)),
        )?;
    }
    Ok(())
}

fn out_page() -> Page {
    step(
        &["Login", "Beta Code"],
        vec![
            say(
                Tone::Strong,
                "Sign out of Beta Code? The key is removed from this machine.",
            ),
            Item::Gap,
            say(
                Tone::Warn,
                "The session's model is on Beta Code. The next request will fail until you choose \
                 another model or sign in again.",
            ),
            Item::Gap,
            choice("No", "stay signed in"),
            choice("Yes", "sign out of Beta Code; the others stay"),
        ],
        "login · Beta Code · ↑↓ move · enter sends No · y yes · n no · esc no",
    )
}

const ADDRESS: &str = "https://auth.example.invalid/oauth/authorize?response_type=code&client_id=\
app_EXAMPLE&redirect_uri=http%3A%2F%2F127.0.0.1%3A1455%2Fauth%2Fcallback&scope=openid%20profile%20\
email%20offline_access&code_challenge=E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM&state=af0ifjsldkj";

fn browser_page() -> Page {
    step(
        &["Login", "Alpha", "Alpha plan"],
        vec![
            say(
                Tone::Plain,
                "Your browser is open at Alpha. Finish there: this screen goes on by itself.",
            ),
            Item::Gap,
            say(Tone::Amber, "✻ waiting for the browser…"),
            Item::Gap,
            say(Tone::Dim, "If no page opened, use this link:"),
            Item::Link(ADDRESS.to_owned()),
            Item::Gap,
            choice("Copy the link", "in one piece"),
            choice("Open the browser again", ""),
            choice(
                "Paste the address",
                "where the browser ended, if it is on another machine",
            ),
        ],
        "login · Alpha · ↑↓ move · enter choose · esc gives up, and nothing is changed",
    )
}

#[test]
fn golden_the_sign_outs_question_and_the_browsers_page() -> TestResult {
    for (name, page) in [("out", out_page()), ("browser", browser_page())] {
        golden(
            name,
            &[100, 80, 60].map(|width| frame(&page, 0, width, false)),
        )?;
    }
    Ok(())
}

/// The rows of the address are cut, never shortened: copied as their joins
/// say, they are the address.
#[test]
fn the_link_is_whole_and_copies_in_one_piece() {
    for width in [60, 80, 100] {
        let laid = login::screen(&browser_page(), 0, room(width, false), 40);
        let mut copied = String::new();
        let mut on = false;
        for line in &laid.rows {
            let body = line.text.get(line.chrome..).unwrap_or_default();
            if body.starts_with("https://") {
                on = true;
            } else if line.joins != Join::Cut {
                on = false;
            }
            if on {
                copied.push_str(body);
            }
        }
        assert_eq!(copied, ADDRESS, "{width}");
    }
}

/// A press on any row of a choice makes it, the focused one is filled, and
/// a screen too short for everything shows the focused row.
#[test]
fn rows_say_what_they_choose_and_the_focus_is_shown() {
    let laid = login::screen(&three(), 1, room(100, false), 24);
    let of = |choice| {
        (laid.hits.iter().enumerate())
            .filter(|(_, hit)| **hit == Some(choice))
            .map(|(row, _)| row)
            .collect::<Vec<_>>()
    };
    assert_eq!([of(0), of(1), of(2)].map(|rows| rows.len()), [2, 2, 2]);
    let filled: Vec<usize> = (laid.rows.iter().enumerate())
        .filter(|(_, line)| line.fill == Fill::Focus)
        .map(|(row, _)| row)
        .collect();
    assert_eq!(filled, of(1));
    assert_eq!(laid.rows.len(), 24);
    for height in [6, 9, 14] {
        let short = login::screen(&browser_page(), 2, room(60, false), height);
        assert!(short.hits.contains(&Some(2)), "{height}");
        assert!(short.rows.len() <= height);
    }
}

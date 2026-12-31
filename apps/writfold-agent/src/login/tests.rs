//! The screen's steps, over providers made up here.
use super::card::{Notice, Way};
use super::*;
use writfold_harness_view::login::{Item, Provider, State};

fn way(kind: Kind, name: &str) -> Way {
    Way {
        kind,
        name: name.to_owned(),
        label: name.to_owned(),
        note: "pay as you go".to_owned(),
        page: None,
        places: vec![("https://api.example.invalid/v1".to_owned(), String::new())],
        notice: None,
        said: None,
        plan_key: false,
    }
}

fn card(id: &str, held: Held, ways: Vec<Way>) -> Card {
    Card {
        id: id.to_owned(),
        row: Provider {
            name: id.to_uppercase(),
            state: State::NotSignedIn,
            kind: "API key".to_owned(),
            whose: "…7f3a".to_owned(),
            detail: Vec::new(),
            left: None,
        },
        ways,
        held,
        here: id == "alpha",
        file: "~/auth.json".to_owned(),
    }
}

fn dialog() -> Dialog {
    let places = Way {
        places: vec![
            (
                "https://api.one.invalid/v1".to_owned(),
                "outside".to_owned(),
            ),
            ("https://api.two.invalid/v1".to_owned(), "inside".to_owned()),
        ],
        ..way(Kind::Key, "key")
    };
    let noticed = Way {
        notice: Some(Notice {
            lines: vec!["a note".to_owned()],
            page: "https://example.invalid/policy".to_owned(),
            instead: Some(0),
        }),
        ..way(Kind::Key, "plan key")
    };
    Dialog::new(
        vec![
            card(
                "alpha",
                Held::Plan,
                vec![way(Kind::Browser, "plan"), way(Kind::Key, "key")],
            ),
            card("beta", Held::Nothing, vec![places]),
            card("gamma", Held::Nothing, vec![way(Kind::Key, "key"), noticed]),
            card(
                "delta",
                Held::Environment("DELTA_KEY".to_owned()),
                vec![way(Kind::Key, "key")],
            ),
        ],
        "alpha/model".to_owned(),
    )
}

fn shown(dialog: &Dialog) -> String {
    let words = |item: &Item| match item {
        Item::Text(_, text) | Item::Link(text) => text.clone(),
        Item::Choice { label, note } => format!("{label} {note}"),
        Item::Provider(row) => row.name.clone(),
        _ => String::new(),
    };
    let page = dialog.page();
    let items: Vec<String> = page.items.iter().map(words).collect();
    format!("{}\n{}", page.crumbs.join(" > "), items.join("\n"))
}

#[test]
fn digits_arrows_and_a_press_choose_and_esc_steps_back_out() {
    for keys in [vec![Key::Digit(2)], vec![Key::Down, Key::Enter]] {
        let mut dialog = dialog();
        for key in keys {
            assert_eq!(dialog.key(key), Move::Stay);
        }
        assert!(
            shown(&dialog).starts_with("Login > BETA"),
            "{}",
            shown(&dialog)
        );
    }
    let mut dialog = dialog();
    assert_eq!(dialog.choose(1), Move::Stay);
    assert!(shown(&dialog).starts_with("Login > BETA"));
    assert_eq!(dialog.key(Key::Esc), Move::Stay);
    assert_eq!(dialog.focus(), 1);
    assert_eq!(dialog.key(Key::Digit(9)), Move::Stay);
    assert_eq!(dialog.key(Key::Esc), Move::Close);
}

#[test]
fn a_provider_with_places_asks_where_and_the_key_goes_there_and_no_frame_holds_it() {
    let mut dialog = dialog();
    dialog.key(Key::Digit(2));
    dialog.key(Key::Digit(1));
    assert!(shown(&dialog).contains("Where is your account?"));
    dialog.key(Key::Digit(2));
    assert_eq!(dialog.stage(), 2);
    dialog.masked(4);
    assert_eq!(dialog.entered(Hidden::new("  ".into())), Move::Stay);
    let sent = dialog.entered(Hidden::new("sk-SECRET".into()));
    assert_eq!(
        sent,
        Move::Do(Task::Key {
            provider: "beta".to_owned(),
            base: "https://api.two.invalid/v1".to_owned(),
            key: Hidden::new("sk-SECRET".into()),
            plan: false,
        })
    );
    assert!(!format!("{sent:?}").contains("SECRET"));
    assert_eq!(dialog.stage(), 3);
    assert!(shown(&dialog).contains("checking with api.two.invalid"));
    assert!(!shown(&dialog).contains("SECRET"));
    assert_eq!(dialog.key(Key::Esc), Move::Do(Task::Cancel));
}

#[test]
fn a_refused_key_leaves_the_masked_row_and_the_other_outcomes_say_so() {
    let base = "https://api.one.invalid/v1";
    let typed = || {
        let mut dialog = dialog();
        dialog.key(Key::Digit(3));
        dialog.key(Key::Digit(1));
        dialog.entered(Hidden::new("sk-x".into()));
        dialog
    };
    let mut refused = typed();
    refused.checked(&Checked::Refused(401), base);
    assert_eq!(refused.stage(), 2);
    assert!(refused.failed_unseen() && refused.busy());
    assert!(shown(&refused).contains("refused the key (401). Nothing was stored."));
    assert_eq!(refused.said(), None);
    let mut works = typed();
    works.checked(&Checked::Models(vec!["m1".into(), "m2".into()]), base);
    assert!(shown(&works).contains("✓ the key works · 2 models"));
    assert!(!works.busy());
    assert_eq!(works.said(), Some("signed in to GAMMA · 2 models".into()));
    assert_eq!(works.key(Key::Digit(2)), Move::Do(Task::Models));
    let mut silent = typed();
    silent.checked(&Checked::Silent("no answer".into()), base);
    assert!(shown(&silent).contains("Stored, not checked."));
    assert_eq!(
        silent.said(),
        Some("signed in to GAMMA · stored, not checked".into())
    );
}

#[test]
fn a_notice_comes_first_and_not_now_is_the_default() {
    let mut dialog = dialog();
    dialog.key(Key::Digit(3));
    dialog.key(Key::Digit(2));
    assert!(shown(&dialog).contains("a note"));
    assert_eq!(dialog.focus(), 0);
    dialog.key(Key::Enter);
    assert_eq!(dialog.stage(), 1, "not now asks for no key");
    for choice in [2, 3] {
        let mut again = self::dialog();
        again.key(Key::Digit(3));
        again.key(Key::Digit(2));
        again.key(Key::Digit(choice));
        assert_eq!(again.stage(), 2, "{choice}");
    }
}

#[test]
fn sign_out_asks_with_no_in_focus_and_the_environments_key_cannot_be_removed() {
    let mut dialog = dialog();
    dialog.key(Key::SignOut);
    assert!(shown(&dialog).contains("Sign out of ALPHA?"));
    assert!(shown(&dialog).contains("The session's model is on ALPHA"));
    assert_eq!(dialog.key(Key::Enter), Move::Stay, "Enter sends No");
    assert_eq!(dialog.stage(), 1);
    dialog.key(Key::SignOut);
    assert_eq!(
        dialog.key(Key::Yes),
        Move::Do(Task::SignOut("alpha".to_owned()))
    );
    dialog.told("signed out of ALPHA".into());
    assert!(shown(&dialog).contains("signed out of ALPHA"));
    dialog.key(Key::Down);
    dialog.key(Key::Down);
    dialog.key(Key::Down);
    assert_eq!(dialog.key(Key::SignOut), Move::Stay);
    assert!(shown(&dialog).contains("set by DELTA_KEY in the environment"));
    assert!(!shown(&dialog).contains("Sign out of"));
}

#[test]
fn the_browsers_page_shows_the_whole_link_and_takes_the_address_back_hidden() {
    let mut dialog = dialog();
    dialog.key(Key::Digit(1));
    assert_eq!(
        dialog.key(Key::Digit(1)),
        Move::Do(Task::Browser("alpha".to_owned()))
    );
    assert_eq!(dialog.stage(), 3);
    let url = format!("https://auth.example.invalid/a?{}", "a=b&".repeat(40));
    dialog.progress(&Progress::Url {
        link: "http://127.0.0.1:1455/Ab_c-123".into(),
        url: url.clone(),
        opened: false,
    });
    assert!(shown(&dialog).contains(&url));
    assert!(shown(&dialog).contains("No browser could be opened."));
    assert_eq!(dialog.key(Key::Digit(1)), Move::Do(Task::Copy(url.clone())));
    assert_eq!(dialog.key(Key::Digit(2)), Move::Do(Task::Open(url)));
    dialog.key(Key::Digit(3));
    assert_eq!(dialog.stage(), 2);
    let back = Hidden::new("http://127.0.0.1:1455/auth/callback?code=SECRET".into());
    assert_eq!(dialog.entered(back.clone()), Move::Do(Task::Pasted(back)));
    assert!(!shown(&dialog).contains("SECRET"));
    assert_eq!(dialog.key(Key::Esc), Move::Do(Task::Cancel));
}

#[test]
fn a_403_asks_whether_to_keep_the_key_starting_on_no() {
    let base = "https://api.one.invalid/v1";
    let forbidden = || {
        let mut dialog = dialog();
        dialog.key(Key::Digit(3));
        dialog.key(Key::Digit(1));
        dialog.entered(Hidden::new("sk-x".into()));
        dialog.checked(
            &Checked::Forbidden {
                code: 403,
                said: "Missing scopes".into(),
            },
            base,
        );
        dialog
    };
    let mut asked = forbidden();
    assert!(shown(&asked).contains("Missing scopes"));
    assert!(asked.busy() && asked.focus() == 0);
    assert_eq!(asked.key(Key::Enter), Move::Do(Task::Keep(false)));
    assert_eq!(forbidden().key(Key::Esc), Move::Do(Task::Keep(false)));
    assert_eq!(forbidden().key(Key::Yes), Move::Do(Task::Keep(true)));
    let mut unsent = forbidden();
    unsent.checked(
        &Checked::Unsent("this sign-in is not for that address".into()),
        base,
    );
    assert!(shown(&unsent).contains("not for that address. Nothing was stored."));
    assert_eq!(unsent.said(), None);
}

#[test]
fn x_is_offered_only_where_something_can_be_signed_out() {
    let keys = |held| {
        Dialog::new(vec![card("alpha", held, Vec::new())], String::new())
            .page()
            .keys
    };
    assert!(keys(Held::Key)[0].contains("x signs out"));
    for held in [Held::Nothing, Held::Environment("A_KEY".into())] {
        assert!(!keys(held)[0].contains("x signs out"));
    }
}

#[test]
fn on_provider_and_sign_out_provider_open_directly_at_target() {
    let d = Dialog::on_provider(dialog().cards, "alpha/m".into(), "beta");
    assert!(d.is_some());
    let d = d.unwrap_or_else(dialog);
    assert_eq!(d.focus(), 1);
    assert_eq!(d.stage(), 1);

    let out = Dialog::sign_out_provider(dialog().cards, "alpha/m".into(), "alpha");
    assert!(out.is_some());
    let mut out = out.unwrap_or_else(dialog);
    assert!(shown(&out).contains("Sign out of ALPHA?"));
    assert_eq!(out.focus(), 0, "starts on No");
    assert_eq!(out.key(Key::Yes), Move::Do(Task::SignOut("alpha".into())));
}

#[test]
fn post_check_works_page_shows_left_windows_when_stated() {
    let mut d = dialog();
    d.key(Key::Digit(3));
    d.key(Key::Digit(1));
    d.entered(Hidden::new("sk-test".into()));
    d.checked_with(
        &Checked::Models(vec!["m1".into(), "m2".into()]),
        "https://api.one.invalid/v1",
        vec![
            LeftWindow {
                label: "month".into(),
                left: 91,
                resets: Some("8 Jan 06:00".into()),
            },
            LeftWindow {
                label: "5 hours".into(),
                left: 100,
                resets: None,
            },
        ],
    );
    let page = d.page();
    let windows: Vec<&Item> = page
        .items
        .iter()
        .filter(|i| matches!(i, Item::Window { .. }))
        .collect();
    assert_eq!(windows.len(), 2);
}

#[test]
fn real_zai_card_blocks_plan_key_behind_mandatory_notice_starting_on_not_now() -> Result<(), String>
{
    let tmp = crate::auth::tests::Tmp::new("zai-card")?;
    let store = crate::auth::store::Store::at(tmp.path().join("auth.json"));
    let src = crate::auth::Source::with(
        crate::providers::OPENAI,
        Some(store),
        std::sync::Arc::new(|_| None),
        || 1_000,
        None,
    );
    let cards = card::cards(&src, "openai", 0);
    let mut d = Dialog::on_provider(cards, "openai/gpt-6.3-astra".into(), "zai")
        .ok_or("missing zai card")?;
    // Open Z.ai ways: pay-as-you-go is 1, GLM Coding Plan is 2.
    d.key(Key::Enter);
    assert!(shown(&d).contains("Paste an API key"));
    assert!(shown(&d).contains("Paste a GLM Coding Plan key"));
    // Choosing 2 opens mandatory policy notice starting on Not now (focus 0).
    d.key(Key::Digit(2));
    let notice_text = shown(&d);
    assert!(
        notice_text.contains(crate::providers::ZAI_USAGE_POLICY),
        "{notice_text}"
    );
    assert!(notice_text.contains("Not now"), "{notice_text}");
    assert_eq!(d.focus(), 0);
    // Enter alone does NOT reach key entry!
    d.key(Key::Enter);
    assert_eq!(d.stage(), 1, "Enter on Not now must not open key entry");

    // Re-open notice and choose 3 ("Use my plan key anyway") -> reaches key row with plan=true.
    d.key(Key::Digit(2));
    d.key(Key::Digit(3));
    assert_eq!(d.stage(), 2);
    let task = d.entered(Hidden::new("sk-zai-plan-key".into()));
    assert_eq!(
        task,
        Move::Do(Task::Key {
            provider: "zai".into(),
            base: crate::providers::ZAI_BASE_PLAN.into(),
            key: Hidden::new("sk-zai-plan-key".into()),
            plan: true,
        })
    );
    Ok(())
}

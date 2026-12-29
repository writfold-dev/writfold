//! The screen asks the engine for nothing, leaves the draft as it was, and
//! gives way to a box that nothing typed for it can answer (#1120).
use super::*;
use crate::{
    auth::Hidden,
    auth::tests::Tmp,
    edge::{Input, look::RawEvent},
    load::agents,
    login::{Key, card},
    theme::cells,
};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyModifiers};
use std::path::Path;
use writfold_harness::{
    event::View,
    id::{AgentId, CallId, RequestId},
};
use writfold_harness_view::{clock::Cause, status::Fields};

const SIZE: Size = Size {
    width: 100,
    height: 24,
};

type Screen = Inline<Vec<u8>>;

/// A home of its own: nothing of the operator's is read.
fn cards(home: &Path) -> Vec<Card> {
    let store = crate::auth::store::Store::at(home.join("auth.json"));
    let env = std::sync::Arc::new(|_: &str| None);
    let source = crate::auth::Source::with(
        crate::auth::OPENAI,
        Some(store),
        env,
        crate::auth::now,
        None,
    );
    card::cards(&source, "openai", 0)
}

struct Session {
    present: Present,
    screen: Screen,
    scene: Scene,
    now: u64,
}

impl Session {
    fn open(home: &Path) -> io::Result<Self> {
        let mut present = Present::new(Fields::default(), cells);
        present.surface.load("half a thought");
        present.open_login(Dialog::new(cards(home), String::new()));
        let mut session = Session {
            present,
            screen: Inline::new(Vec::new()),
            scene: agents(),
            now: 0,
        };
        session.paint()?;
        Ok(session)
    }

    fn paint(&mut self) -> io::Result<()> {
        self.now = self.now.saturating_add(2_000);
        self.present.clock.mark(Cause::Stream);
        let (screen, scene) = (&mut self.screen, &self.scene);
        self.present.paint(self.now, screen, scene, SIZE).map(drop)
    }

    fn input(&mut self, input: Input) -> io::Result<Step> {
        self.present
            .input(input, &mut self.screen, &self.scene, SIZE)
    }

    fn ask(&mut self) {
        self.scene.apply(&View::Asked {
            request: RequestId(1),
            agent: AgentId::MAIN,
            call: CallId(1),
            place: 0,
            tool: "run".into(),
            subject: "git push origin main".into(),
            argv: None,
            question: None,
            detail: Box::default(),
        });
    }

    fn open_now(&self) -> bool {
        self.present.login.is_some()
    }

    fn frame(self) -> io::Result<String> {
        Ok(String::from_utf8_lossy(&self.screen.finish()?).into_owned())
    }
}

fn key(code: KeyCode) -> Event {
    Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
}

#[test]
fn leaving_at_any_stage_asks_the_engine_for_nothing_and_keeps_the_draft() -> io::Result<()> {
    let home = Tmp::new("screen-0").map_err(io::Error::other)?;
    let walks: [&[Key]; 4] = [
        &[],
        &[Key::Enter],
        &[Key::Enter, Key::Digit(2)],
        &[Key::SignOut],
    ];
    for walk in walks {
        let mut session = Session::open(home.path())?;
        assert!(session.present.paging() && session.present.local.login != 0);
        let before = session.scene.clone();
        for one in walk {
            assert_eq!(session.input(Input::Login(*one))?, Step::Continue);
            session.paint()?;
        }
        for _ in 0..3 {
            let step = session.input(Input::Login(Key::Esc))?;
            assert!(!matches!(step, Step::Answer(_)));
            session.paint()?;
        }
        assert!(!session.open_now() && session.present.local.login == 0);
        assert_eq!(session.present.surface.typed(), "half a thought");
        assert_eq!(session.scene, before);
    }
    Ok(())
}

/// Enter read in the same read as the box opened reaches the loop after the
/// screen has given way, and does nothing; what the input thread reads until
/// the box takes keys is dropped, and so is a paste that began before it.
#[test]
fn nothing_typed_for_the_screen_answers_the_box_it_gives_way_to() -> io::Result<()> {
    let home = Tmp::new("screen-1").map_err(io::Error::other)?;
    let mut session = Session::open(home.path())?;
    let late = session.present.reader.take(
        key(KeyCode::Enter),
        (session.now, session.now, std::time::Instant::now()),
        &mut session.present.local,
        &mut session.present.owner,
    );
    session.ask();
    session.paint()?;
    assert!(!session.open_now(), "the list gives way at once");
    for input in late {
        assert_eq!(session.input(input)?, Step::Continue);
    }
    for event in [
        key(KeyCode::Enter),
        key(KeyCode::Char('y')),
        key(KeyCode::Char('1')),
        Event::Paste("sk-SECRET".into()),
    ] {
        let got = session.present.reader.take(
            event.clone(),
            (session.now, session.now, std::time::Instant::now()),
            &mut session.present.local,
            &mut session.present.owner,
        );
        assert_eq!(got, Vec::new(), "{event:?}");
    }
    // Dropped keys count as typing: the box waits them out.
    session.after(900)?;
    assert!(!session.present.owner.boxed());
    session.after(200)?;
    assert!(session.present.owner.boxed());
    // The end of a paste that began before the box.
    let paste = session.present.reader.take(
        Event::Paste("RET".into()),
        (session.now, session.now, std::time::Instant::now()),
        &mut session.present.local,
        &mut session.present.owner,
    );
    assert_eq!(paste, Vec::new());
    let answer = session.present.reader.take(
        key(KeyCode::Char('y')),
        (session.now, session.now, std::time::Instant::now()),
        &mut session.present.local,
        &mut session.present.owner,
    );
    assert!(!answer.is_empty());
    Ok(())
}

#[test]
fn a_key_being_typed_keeps_the_screen_with_a_line_that_says_who_waits() -> io::Result<()> {
    let home = Tmp::new("screen-2").map_err(io::Error::other)?;
    let mut session = Session::open(home.path())?;
    session.input(Input::Login(Key::Enter))?;
    session.input(Input::Login(Key::Digit(2)))?;
    session.input(Input::Masked(3))?;
    session.ask();
    session.paint()?;
    assert!(session.open_now());
    session.input(Input::Login(Key::Esc))?;
    session.paint()?;
    assert!(!session.open_now() && !session.present.owner.boxed());
    let written = session.frame()?;
    assert!(
        written.contains("is waiting for your answer"),
        "{written:?}"
    );
    Ok(())
}

/// A key the provider refused is read before the screen gives way.
#[test]
fn a_failed_check_stays_until_a_key() -> io::Result<()> {
    let home = Tmp::new("screen-3").map_err(io::Error::other)?;
    let mut session = Session::open(home.path())?;
    session.input(Input::Login(Key::Enter))?;
    session.input(Input::Login(Key::Digit(2)))?;
    session.input(Input::Entered(Hidden::new("sk-x".into())))?;
    session.ask();
    session
        .present
        .login_checked(&Checked::Refused(401), "https://api.example.invalid/v1");
    session.paint()?;
    session.paint()?;
    assert!(session.open_now(), "the reason is on the screen");
    session.input(Input::Masked(1))?;
    session.paint()?;
    assert!(!session.open_now());
    Ok(())
}

/// A check that passed while an agent waits says its result over the prompt.
#[test]
fn a_step_that_ends_by_itself_says_so_over_the_prompt_as_the_box_opens() -> io::Result<()> {
    let home = Tmp::new("screen-4").map_err(io::Error::other)?;
    let mut session = Session::open(home.path())?;
    session.input(Input::Login(Key::Enter))?;
    session.input(Input::Login(Key::Digit(2)))?;
    session.input(Input::Entered(Hidden::new("sk-x".into())))?;
    session.ask();
    session.paint()?;
    assert!(session.open_now(), "the check is under way");
    let models = Checked::Models(vec!["m".into()]);
    session
        .present
        .login_checked(&models, "https://api.example.invalid/v1");
    session.paint()?;
    assert!(!session.open_now());
    assert_eq!(
        session.present.note.as_deref(),
        Some("signed in to OpenAI · 1 models")
    );
    Ok(())
}

/// A press on any row of a choice makes it, as Enter would.
#[test]
fn a_press_on_a_row_chooses_it() -> io::Result<()> {
    let home = Tmp::new("screen-press").map_err(io::Error::other)?;
    let mut session = Session::open(home.path())?;
    // The breadcrumb, the rule and a blank row are over the provider's two.
    session.input(Input::Click {
        column: 8,
        row: 4,
        at: std::time::Instant::now(),
        came_ms: session.now,
    })?;
    session.paint()?;
    assert_eq!(session.input(Input::Login(Key::Esc))?, Step::Continue);
    session.paint()?;
    assert!(session.open_now(), "Esc came back from the provider");
    session.input(Input::Login(Key::Esc))?;
    session.paint()?;
    assert!(!session.open_now());
    Ok(())
}

impl Session {
    /// A frame `ms` after the last.
    fn after(&mut self, ms: u64) -> io::Result<()> {
        self.now = self.now.saturating_add(ms);
        self.present.clock.mark(Cause::Stream);
        let (screen, scene) = (&mut self.screen, &self.scene);
        self.present.paint(self.now, screen, scene, SIZE).map(drop)
    }
}

/// A terminal without bracketed paste sends a paste as plain keys over
/// several reads: none of them, nor the Enter at its end, reaches the box.
#[test]
fn a_key_typed_one_character_at_a_time_across_the_moment_reaches_nothing() -> io::Result<()> {
    let home = Tmp::new("screen-chars").map_err(io::Error::other)?;
    let mut session = Session::open(home.path())?;
    session.ask();
    session.after(100)?;
    for letter in "sk-proj-abcdefghijklmnopqrstuvwxyz".chars() {
        let got = session.present.reader.take(
            key(KeyCode::Char(letter)),
            (session.now, session.now, std::time::Instant::now()),
            &mut session.present.local,
            &mut session.present.owner,
        );
        assert_eq!(got, Vec::new(), "{letter}");
        session.after(100)?;
        assert!(!session.present.owner.boxed(), "{letter}");
    }
    let enter = session.present.reader.take(
        key(KeyCode::Enter),
        (session.now, session.now, std::time::Instant::now()),
        &mut session.present.local,
        &mut session.present.owner,
    );
    assert_eq!(enter, Vec::new());
    session.after(2_000)?;
    session.after(100)?;
    assert!(session.present.owner.boxed());
    Ok(())
}

#[test]
fn a_held_key_does_not_lock_the_box_and_esc_and_ctrl_c_always_work() -> io::Result<()> {
    let home = Tmp::new("screen-held").map_err(io::Error::other)?;
    let mut session = Session::open(home.path())?;
    session.ask();
    session.after(100)?;
    let esc = session.present.reader.take(
        key(KeyCode::Esc),
        (session.now, session.now, std::time::Instant::now()),
        &mut session.present.local,
        &mut session.present.owner,
    );
    assert!(!esc.is_empty());
    let stop = Event::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    let ctrlc = session.present.reader.take(
        stop,
        (session.now, session.now, std::time::Instant::now()),
        &mut session.present.local,
        &mut session.present.owner,
    );
    assert!(!ctrlc.is_empty());
    let mut frames = 0_u32;
    while !session.present.owner.boxed() && frames < 40 {
        let raw = RawEvent::Event {
            event: key(KeyCode::Char('j')),
            came_ms: session.now,
            read_ms: session.now,
        };
        session.input(Input::Terminal(raw))?;
        session.after(500)?;
        frames = frames.saturating_add(1);
    }
    assert!(session.present.owner.boxed());
    assert!(frames >= 10, "{frames}");
    Ok(())
}

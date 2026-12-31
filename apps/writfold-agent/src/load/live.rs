//! The standard load in real time, in a real terminal, with the prompt
//! editor live (`writfold --load-live SECONDS`). A PTY or tmux
//! script types into it and reads the screen, so key to painted cell and
//! launch to first prompt are measured outside this process, through the
//! terminal (`tests/inline.py`).
use super::{Mix, start_call, views};
use crate::edge::{self, PASS_TIME};
use crate::inline::Inline;
use crate::present::{Present, Size, Step};
use crate::terminal::Terminal;
use crate::theme::cells as letter_cells;
use std::io::{self, Stdout, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use writfold_harness::detail::Detail;
use writfold_harness::event::Granted;
use writfold_harness::{
    event::{Closure, View},
    id::{AgentId, CallId, RequestId},
    question::Question,
};
use writfold_harness_view::{clock::Cause, scene::Scene, status::Fields};

fn place() -> Fields {
    Fields {
        model: Some("load test".into()),
        ..Fields::default()
    }
}

/// The load due since `applied` (in ms), up to `now` or [`PASS_TIME`] of
/// work, whichever comes first. The millisecond applied up to.
fn catch_up(scene: &mut Scene, call: &mut CallId, applied: u64, now: u64, mix: Mix) -> u64 {
    let begun = Instant::now();
    let mut due = Vec::new();
    let mut ms = applied;
    while ms < now && begun.elapsed() < PASS_TIME {
        if mix == Mix::Tool && ms.is_multiple_of(super::CALL_MS) {
            *call = start_call(ms, scene);
        }
        due.clear();
        views(ms, mix, *call, &mut due);
        for view in &due {
            scene.apply(view);
        }
        ms = ms.saturating_add(1);
    }
    ms
}

/// With `WRITFOLD_LOAD_SHOTS` set, the decide mode raises the requests the
/// site's screens show: a folder, a step that is owed and the network, each
/// with the detail the engine builds from the call's own arguments.
fn raise_shots(scene: &mut Scene) {
    use writfold_harness::tool::{Call, Kind};
    let wanted = [
        (
            "cargo doc --no-deps",
            r#"{"read":["/usr/share/doc"],"write":["~/out"],"why":"the docs are built outside the tree"}"#,
            false,
        ),
        ("git push origin main", "{}", true),
        (
            "curl -fsSLO https://example.org/schema.json",
            r#"{"network":true,"why":"the schema is only published online"}"#,
            false,
        ),
    ];
    for (place, (subject, args, owed)) in wanted.into_iter().enumerate() {
        let call = Call {
            id: CallId(900 + place as u64),
            agent: AgentId(place as u32 + 1),
            tool: "run".into(),
            kind: Kind::Shell,
            subject: subject.into(),
            args: args.into(),
            net: false,
            shows: Vec::new(),
            commit: None,
        };
        let wants = crate::tools::effects::scripted(&call);
        let mut detail = writfold_harness::detail::of(&call, crate::digest::of(&call), &wants);
        if owed {
            detail.owed = Some((
                "the unit gate has not passed on this change".into(),
                Some("run `writfold kb gate run unit`".into()),
            ));
        }
        scene.apply(&View::Asked {
            request: RequestId(place as u64 + 1),
            agent: call.agent,
            call: call.id,
            place,
            tool: "run".into(),
            subject: subject.into(),
            argv: None,
            question: None,
            detail: Box::new(detail),
        });
    }
}

/// The long one: one line of many flags, or with `WRITFOLD_LOAD_SCRIPT=N` a
/// script of N lines given as a here-document (#1309).
fn long_command() -> String {
    let lines = std::env::var("WRITFOLD_LOAD_SCRIPT").ok();
    if let Some(lines) = lines.and_then(|n| n.parse::<usize>().ok()) {
        let body: String = (1..=lines).map(|n| format!("step_{n:02}()\n")).collect();
        return format!("python3 - <<'PY'\n{body}PY");
    }
    let flags = "--features some-long-feature ".repeat(40);
    format!("cargo test -p harbor {flags}")
}

/// The requests the decide mode raises: a plain command, a long one and
/// one with a control character and a direction override in it.
fn raise(scene: &mut Scene) {
    scene.apply(&View::Approvals {
        held: vec![
            Granted {
                id: 1,
                once: false,
                reach: "the network".into(),
                words: "gh pr".into(),
                digest: "sha256:aa11".into(),
            },
            Granted {
                id: 2,
                once: true,
                reach: "no sandbox".into(),
                words: "make deploy".into(),
                digest: "sha256:bb22".into(),
            },
        ],
    });
    if std::env::var_os("WRITFOLD_LOAD_SHOTS").is_some() {
        return raise_shots(scene);
    }
    let long = long_command();
    let subjects = [
        "git push origin main".to_owned(),
        long,
        "echo \u{1b}[2J\u{202e}gnihton; ls".to_owned(),
    ];
    for (place, subject) in subjects.into_iter().enumerate() {
        let plain = !subject.contains(['\u{1b}', ';']);
        let argv = plain.then(|| subject.split(' ').map(str::to_owned).collect());
        scene.apply(&View::Asked {
            request: RequestId(place as u64 + 1),
            agent: AgentId(place as u32 + 1),
            call: CallId(900 + place as u64),
            place,
            tool: "shell".into(),
            subject,
            argv,
            question: None,
            detail: Box::new(Detail {
                rung: "no sandbox".into(),
                exact: true,
                does: "run outside the sandbox".into(),
                why: (place == 0).then(|| "the push needs the operator's credentials".to_owned()),
                adds: "everything you can do: your files, your network, your credentials".into(),
                without: "a read-only system, a hidden home folder, no network".into(),
                instead: match place {
                    2 => "make ~/src/harbor-sdk a work folder".into(),
                    _ => String::new(),
                },
                ..Detail::default()
            }),
        });
    }
    // And one question, last in line (#549).
    let question = Question {
        text: "Which default should the loader fall back to?".into(),
        options: vec![
            ("1 ms".into(), "as fast as the clock allows".into()),
            ("5 ms".into(), "the old default".into()),
            ("50 ms".into(), "slow, and safe".into()),
        ],
        many: false,
        typed: true,
        grant: false,
        claim: false,
    };
    scene.apply(&View::Asked {
        request: RequestId(4),
        agent: AgentId(4),
        call: CallId(904),
        place: 3,
        tool: "ask".into(),
        subject: question.text.clone(),
        argv: None,
        question: Some(question),
        detail: Box::default(),
    });
}

/// Write one answer where the script reads it, and close its request.
fn record(scene: &mut Scene, log: &std::path::Path, reply: &writfold_harness_view::decide::Reply) {
    let line = match &reply.choice {
        Some(choice) => format!("{} chose {choice:?}\n", reply.request.0),
        None => format!(
            "{} {:?} {} {:?}\n",
            reply.request.0, reply.answer, reply.words, reply.said
        ),
    };
    let written = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .and_then(|mut file| file.write_all(line.as_bytes()));
    drop(written);
    scene.apply(&View::Closed {
        request: reply.request,
        how: Closure::Answered,
        answer: None,
    });
}

fn drive(
    term: &Terminal,
    screen: &mut Inline<Stdout>,
    seconds: u64,
    (mix, decide): (Mix, Option<PathBuf>),
) -> io::Result<()> {
    let mut scene = super::agents();
    let mut present = Present::new(place(), letter_cells);
    if let Some(row) = term.cursor_row() {
        screen.starts_at(row, term.size().1);
    }
    let keys = edge::input(present.reader_wake.clone());
    let started = present.reader_wake.origin();
    let (mut applied, mut call) = (0_u64, CallId(0));
    let end = seconds.saturating_mul(1_000);
    present.clock.mark(Cause::Input);
    let mut raised = false;
    loop {
        let now = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        if now >= end {
            return Ok(());
        }
        if decide.is_some() && !raised && now >= 3_000 {
            raised = true;
            raise(&mut scene);
            present.clock.mark(Cause::Stream);
        }
        let before = applied;
        applied = catch_up(&mut scene, &mut call, applied, now, mix);
        if applied > before {
            present.clock.mark(Cause::Stream);
        }
        let (width, height) = term.size();
        let size = Size { width, height };
        present.paint(now, screen, &scene, size)?;
        let behind = applied < now;
        let sleep = if behind {
            Duration::ZERO
        } else {
            Duration::from_millis(1)
        };
        if let Some(input) = edge::wait(&keys, Some(sleep)) {
            match present.input(input, screen, &scene, size)? {
                Step::Continue
                | Step::Submit(_)
                | Step::Stop(_)
                | Step::StopTask(_)
                | Step::Mail(..)
                | Step::Mode(_)
                | Step::Rewind(_)
                | Step::Login(_)
                | Step::Auth(_)
                | Step::Report(_)
                | Step::Offer(_)
                | Step::Opened(_)
                | Step::SendProvider(_)
                | Step::Goal(_)
                | Step::Allow { .. } => {}
                Step::Slash(command) => slashed(&mut scene, command),
                Step::Answer(replies) => {
                    if let Some(log) = &decide {
                        for reply in &replies {
                            record(&mut scene, log, reply);
                        }
                    }
                }
                Step::TakeBack | Step::Interrupt | Step::Quit => return Ok(()),
            }
        }
    }
}

/// The decide mode has no engine: a command of the composer is answered
/// from the approvals the scene was given, as the engine words it.
fn slashed(scene: &mut Scene, command: writfold_harness_view::slash::Command) {
    use writfold_harness_view::slash::Command;
    let text = match command {
        Command::Approvals => {
            let rows: Vec<String> = scene.approvals.iter().map(Granted::row).collect();
            format!("approvals\n{}", rows.join("\n"))
        }
        Command::Revoke(id) => {
            let held: Vec<Granted> = (scene.approvals.iter())
                .filter(|held| held.id != id || held.once)
                .cloned()
                .collect();
            scene.apply(&View::Approvals { held });
            format!("approval {id} revoked: its command asks again")
        }
        Command::Login(_)
        | Command::Logout(_)
        | Command::Status
        | Command::Settle
        | Command::Tools
        | Command::Usage
        | Command::ShowPlan
        | Command::Compact(_)
        | Command::Diff
        | Command::Find(_)
        | Command::Mode(_)
        | Command::Kb(_)
        | Command::Work(_)
        | Command::Goal(_)
        | Command::Skills
        | Command::Load(_)
        | Command::Agents(_)
        | Command::Help
        | Command::Quit
        | Command::Sessions
        | Command::Reports
        | Command::Report(_)
        | Command::Resume(_)
        | Command::New
        | Command::Models
        | Command::Model(..)
        | Command::Efforts
        | Command::Effort { .. } => "signing in is not part of the load test".to_owned(),
    };
    scene.apply(&View::Notice {
        agent: AgentId::MAIN,
        text,
    });
}

/// Run the load live for `seconds`, then give the terminal back.
pub fn play(seconds: u64, text: bool, decide: Option<PathBuf>) -> io::Result<()> {
    crate::signals::watch();
    let term = Terminal::enter()?;
    let mut screen = Inline::new(io::stdout());
    let mix = if text { Mix::Text } else { Mix::Tool };
    let played = drive(&term, &mut screen, seconds, (mix, decide));
    let finished = screen.finish().map(|_| ());
    term.leave();
    played.and(finished)
}

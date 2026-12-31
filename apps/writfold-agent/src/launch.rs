//! What `writfold-agent` does with its options: the demo, a scripted or
//! one-prompt turn, the packet, or the interactive session on the KB and
//! run [`crate::start`] chose.
mod packet;
mod wrong;

use super::{
    Options, absent, auth, demo, last_word, live, load, provider, roots, session, sessions,
    standings, start,
};
use std::{
    env,
    io::{self, IsTerminal},
    path::{Path, PathBuf},
};
use writfold_harness_view::{
    slash,
    usage::{About, SignIn},
};

pub(crate) fn start(mut options: Options, bounds: crate::inbox::DrivenBounds) -> io::Result<u8> {
    if let Some(seconds) = options.load.load_test {
        return load::print(seconds, options.load.children, &mut io::stdout().lock());
    }
    if let Some(seconds) = options.load.load_live {
        return load::live::play(seconds, options.load.load_text, options.load.load_decide)
            .map(|()| 0);
    }
    if wants_demo(&options) {
        return play_demo(options.once);
    }
    let (record, replay) = (options.record.clone(), options.replay_provider.clone());
    let lenient = options.replay_lenient;
    let (cwd, home) = places()?;
    let interactive_tty = options.prompt.is_none()
        && options.script.is_none()
        && !options.once
        && io::stdin().is_terminal()
        && io::stdout().is_terminal();
    let cwd = match wrong::check_or_pick(cwd, &home, interactive_tty)? {
        Ok(dir) => dir,
        Err(code) => return Ok(code),
    };
    let both_given = options.kb.is_some() && options.run.is_some();
    let kb_chosen = match start::kb(options.kb.clone(), &cwd, &home) {
        Ok(kb) => kb,
        Err(why) => return Ok(refuse(&why)),
    };
    let root = kb_chosen.root.clone();
    if options.accept_tool_roots {
        return roots::accept::ask(&root, &cwd);
    }
    let operator = options.prompt.is_none() && options.script.is_none();
    let loaded = match standings::Settings::load_here(&cwd, &root) {
        Ok(s) => std::sync::Arc::new(s),
        Err(why) => return Ok(refuse(&why)),
    };
    let picked = own_tree(&options, &loaded, (&cwd, &home))
        .and_then(|()| attended(&options, operator))
        .and_then(|()| pick_up(&mut options, &root, &cwd, operator));
    if let Err(why) = picked {
        return Ok(refuse(&why));
    }
    if wrong::leave_for_other_checkout(
        interactive_tty,
        options.run.is_some(),
        (&root, &cwd, &home),
    )? {
        return Ok(0);
    }
    let run = match start::run(options.run.clone(), &root, &cwd) {
        Ok(run) => run,
        Err(why) => return Ok(refuse(&why)),
    };
    let wants_model = options.model.is_some()
        || options.prompt.is_some()
        || (options.script.is_none() && !options.once);
    let interactive = wants_model && options.prompt.is_none();
    if interactive {
        wrong::remember(&cwd, &home, loaded.remembers_projects());
    }
    announce(&kb_chosen, &run, both_given, interactive);
    dispatch(
        options,
        (root, run.id, &home),
        (wants_model, interactive, record, replay, lenient),
        bounds,
        loaded,
    )
}

fn dispatch(
    options: Options,
    (root, run, home): (PathBuf, String, &Path),
    (wants_model, interactive, record, replay, lenient): (
        bool,
        bool,
        Option<PathBuf>,
        Option<PathBuf>,
        bool,
    ),
    bounds: crate::inbox::DrivenBounds,
    loaded: std::sync::Arc<standings::Settings>,
) -> io::Result<u8> {
    if interactive {
        return start_interactive(options, root, run, home, (record, replay, lenient), loaded);
    }
    if let (true, Some(prompt)) = (wants_model, &options.prompt) {
        let tape = tape_of(&record, &replay, lenient).map_err(io::Error::other)?;
        return refused(one_prompt(
            &options,
            root,
            run,
            prompt.clone(),
            tape,
            bounds,
            loaded,
        ));
    }
    if let Some(file) = &options.script {
        return scripted(&options, root, run, file, bounds, loaded);
    }
    if options.once {
        return packet::print_packet(root, run);
    }
    Err(io::Error::other(
        "nothing to do: use --once, --script, --prompt or no option for the session",
    ))
}

fn start_interactive(
    options: Options,
    root: PathBuf,
    run: String,
    home: &Path,
    (record, replay, lenient): (Option<PathBuf>, Option<PathBuf>, bool),
    loaded: std::sync::Arc<standings::Settings>,
) -> io::Result<u8> {
    let tape = tape_of(&record, &replay, lenient).map_err(io::Error::other)?;
    let asked = options.asked_mode();
    let mut model = crate::efforts::model_with(Some(home), &loaded, options.model_id);
    if let Some(prov) = options.model.as_deref().and_then(crate::providers::by_id)
        && !model.0.id.contains('/')
        && prov.id != crate::providers::OPENAI.id
    {
        model.0.id = format!("{}/{}", prov.id, model.0.id);
    }
    live::interactive(
        root,
        run,
        (
            model,
            options.session,
            (!options.no_instructions, asked),
            options.work,
            options.no_kept,
            loaded,
        ),
        tape,
    )
}

/// Say what the start chose, unless the command line gave both. For an
/// interactive full-screen session (#984), keep the KB/run line for the
/// opening block instead of printing a stray line to stderr before full screen.
fn announce(kb: &start::Kb, run: &start::Run, both_given: bool, interactive: bool) {
    if !both_given {
        let text = start::line(kb, run);
        if interactive {
            let first = text.lines().next().unwrap_or(&text).to_owned();
            let _ = start::KB_LINE.set(first);
        } else {
            say(&text);
        }
    }
    if let Some(line) = &run.passed {
        start::PASSED.get_or_init(|| line.clone());
    }
}

/// [`start::own_tree`] under this command line and these harness files.
fn own_tree(
    options: &Options,
    loaded: &standings::Settings,
    (cwd, home): (&Path, &Path),
) -> Result<(), String> {
    use writfold_core::native::approval::Mode;
    let open = options.asked_mode() == Some(Mode::Open);
    start::own_tree(cwd, home, !open || loaded.standings.may_contain(Mode::Open))
}

/// The folder this was started in, and the home folder.
fn places() -> io::Result<(PathBuf, PathBuf)> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let home = home.ok_or_else(|| io::Error::other("HOME is not set; pass --kb DIR"))?;
    Ok((env::current_dir()?, home))
}

/// `--resume`: the session named, or the last written one that can be
/// opened, on the run it was on. With none a new session starts, and says so.
/// With no ID a person is given a person's and a program a program's (#1072).
fn pick_up(options: &mut Options, kb: &Path, cwd: &Path, operator: bool) -> Result<(), String> {
    let Some(named) = options.resume.take() else {
        return Ok(());
    };
    let folder = sessions::Folder::of(kb, cwd)?;
    let found = match named {
        Some(id) => folder.check(&id).map(|run| Some((id, run)))?,
        None => folder.latest(operator),
    };
    match found {
        Some((id, run)) => {
            options.session = Some(id);
            options.run.get_or_insert(run);
        }
        None => say("no earlier session in this work tree; this is a new one"),
    }
    Ok(())
}

/// A sitting that may not start is exit 2 with its one line.
fn refused(ran: io::Result<u8>) -> io::Result<u8> {
    match ran {
        Err(why)
            if why
                .get_ref()
                .is_some_and(|held| held.is::<absent::Refused>()) =>
        {
            Ok(refuse(&why.to_string()))
        }
        ran => ran,
    }
}

/// What the operator is told, and exit 2.
/// Nothing looser than auto without a person at the terminal (#1298).
fn attended(options: &Options, operator: bool) -> Result<(), String> {
    use writfold_core::native::approval::Mode;
    match options.asked_mode() {
        Some(Mode::Flow | Mode::Open) if !operator => Err(
            "flow and open need a person at the terminal: not with --prompt or --script".to_owned(),
        ),
        _ => Ok(()),
    }
}

/// The session of a `--script` file.
fn scripted(
    options: &Options,
    root: PathBuf,
    run: String,
    file: &std::path::Path,
    bounds: crate::inbox::DrivenBounds,
    loaded: std::sync::Arc<standings::Settings>,
) -> io::Result<u8> {
    let at = session::Where {
        kb: root,
        run,
        cwd: env::current_dir()?,
        session: options.session.clone().unwrap_or_else(fresh_session),
        clock: None,
        instructions: !options.no_instructions,
        mode: options.asked_mode(),
        work: options.work.clone(),
        no_kept: options.no_kept,
        settings: Some(loaded),
    };
    let limits = session::DrivenLimits {
        requests: bounds.requests,
        seconds: bounds.seconds,
        cancels: None,
    };
    let ran = session::run_scripted(
        &at,
        file,
        limits,
        &mut crate::signals::Out(io::stdout().lock()),
    );
    refused(ran.map(|(code, _)| code))
}

fn refuse(why: &str) -> u8 {
    last_word::say(format_args!("writfold: {why}"));
    2
}

/// One dim line on stderr, so nothing is chosen silently.
fn say(text: &str) {
    if !io::stderr().is_terminal() {
        last_word::say(text);
        return;
    }
    let theme = crate::theme::Theme::detect();
    let dim = theme.tone(writfold_harness_view::line::Tone::Dim);
    if dim.is_empty() {
        last_word::say(text);
    } else {
        last_word::say(format_args!("{dim}{text}\x1b[0m"));
    }
}

/// The recording or replay the options ask for, or none.
fn tape_of(
    record: &Option<PathBuf>,
    replay: &Option<PathBuf>,
    lenient: bool,
) -> Result<provider::Tape, String> {
    match (record, replay) {
        (Some(file), _) => provider::Tape::record(file),
        (_, Some(file)) => {
            provider::Tape::replay(file).map(|tape| if lenient { tape.lenient() } else { tape })
        }
        _ => Ok(provider::Tape::Off),
    }
}

/// A session ID no other session has: short, from the process and the time.
pub(crate) fn fresh_session() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let hash = crate::digest::of_text(&format!("{}-{nanos}", std::process::id()));
    hash.trim_start_matches("sha256:").chars().take(8).collect()
}

/// `--demo`, or a bare `--once`: the canned session, with no project.
fn wants_demo(options: &Options) -> bool {
    let bare_once = options.once
        && options.kb.is_none()
        && options.run.is_none()
        && options.model.is_none()
        && options.prompt.is_none()
        && options.script.is_none()
        && !options.accept_tool_roots;
    options.demo || bare_once
}

/// The canned session: its transcript with `--once`, else live.
fn play_demo(once: bool) -> io::Result<u8> {
    if once {
        return demo::once(&mut io::stdout().lock());
    }
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(io::Error::other(
            "interactive mode needs a terminal; use --once",
        ));
    }
    demo::play().map(|()| 0)
}

/// What `--prompt /usage` is told of the model and the sign-in.
fn about(model: &str, source: &auth::Source, loaded: &standings::Settings) -> About {
    let sign_in = if source.plan() {
        Some(SignIn::Plan {
            page: auth::USAGE.to_owned(),
        })
    } else {
        source.keyed().then_some(SignIn::Key)
    };
    let cut_at = provider::due_at(
        env::var("WRITFOLD_COMPACT_AT")
            .ok()
            .and_then(|text| text.trim().parse().ok()),
        loaded.compact_at(),
        model,
    );
    About {
        provider: source.provider().name,
        cut_at,
        model: Some(model.to_owned()),
        window: crate::providers::models::window(model),
        sign_in,
        ..About::default()
    }
}

/// One `--prompt` turn against the model, then exit.
fn one_prompt(
    options: &Options,
    root: PathBuf,
    run: String,
    prompt: String,
    tape: provider::Tape,
    bounds: crate::inbox::DrivenBounds,
    loaded: std::sync::Arc<standings::Settings>,
) -> io::Result<u8> {
    let home = env::var_os("HOME").map(PathBuf::from);
    let (choice, _) =
        crate::efforts::model_with(home.as_deref(), &loaded, options.model_id.clone());
    let unused = crate::efforts::Kept::open_with(home.as_deref(), Some(&loaded)).unused(&choice.id);
    if let Some(line) = unused.filter(|_| options.session.is_none()) {
        last_word::say(line);
    }
    let provider_row = crate::providers::for_model(options.model.as_deref(), &choice.id);
    if !tape.replaying() && slash::parse(&prompt) != Ok(slash::Command::Usage) {
        packet::check_absent_provider(provider_row, &loaded)?;
    }
    let source = auth::Source::standard(provider_row, Some(root.clone()));
    let about = about(&choice.id, &source, &loaded);
    let mut model = provider::OpenAi::from_source(choice, tape, source, true)
        .map_err(|why| io::Error::other(format!("cannot start the model: {why}")))?;
    let at = session::Where {
        kb: root,
        run,
        cwd: env::current_dir()?,
        session: options.session.clone().unwrap_or_else(fresh_session),
        clock: None,
        instructions: !options.no_instructions,
        work: options.work.clone(),
        no_kept: options.no_kept,
        mode: options.asked_mode(),
        settings: Some(loaded),
    };
    model.set_record(at.record());
    let cancels = model.canceller();
    let sig_cancels = std::sync::Arc::clone(&cancels);
    crate::signals::at_signal(move || sig_cancels.end());
    if slash::parse(&prompt) == Ok(slash::Command::Usage) {
        let out = &mut io::stdout().lock();
        session::usage::print(&at, &mut model, &about, out)?;
        return Ok(0);
    }
    let out = &mut crate::signals::Out(io::stdout().lock());
    let limits = session::DrivenLimits {
        requests: bounds.requests,
        seconds: bounds.seconds,
        cancels: Some(cancels),
    };
    let (code, _) = session::run_driven(&at, prompt, &mut model, limits, out)?;
    Ok(code)
}

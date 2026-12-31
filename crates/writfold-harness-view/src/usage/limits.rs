//! What is left (#1115), first on the Overview: the provider, how it is
//! signed in to and who said the numbers, then a row a window, the saved
//! resets and the credits. With no statement there is no meter, only what
//! to run and the page.
mod multi;
pub use multi::ProviderLeft;
use multi::draw_provider_block;

use super::{
    About, MARGIN, SignIn,
    asked::{Answer, Asked, Credits},
    ended,
    windows::{Clock, Row, column, dim, expiry, named, stamp, table},
};
use crate::cells::{Room, cells, fit_line, joined};
use crate::{
    line::{Line, Tone},
    scene::Scene,
};
use writfold_harness::event::Stated;

const NOTHING: &str =
    "No response in this session stated a limit or a reset time, so none is drawn.";
/// The column of the provider's name.
const PROVIDER: usize = 12;

/// Where the statement of a response's headers came from.
enum From<'a> {
    Request(String, u64, &'a Stated),
    Earlier(&'a Stated),
}

/// The newest statement of this session; before its first request, the
/// newest the record holds for this sign-in.
fn stated<'a>(scene: &'a Scene, about: &'a About) -> Option<From<'a>> {
    if let Some((agent, request, stated)) = &scene.limits {
        let name = (scene.agents.iter()).find(|row| row.agent == *agent);
        let name = name.map_or_else(String::new, |row| crate::decide::escape(&row.name));
        return Some(From::Request(name, *request, stated));
    }
    if scene.agents.iter().any(|row| row.spent.requests > 0) {
        return None;
    }
    let via = match about.sign_in.as_ref()? {
        SignIn::Plan { .. } => "plan",
        SignIn::Key => "key",
    };
    let super::Record::Read(past) = &about.record else {
        return None;
    };
    past.stated.get(via).map(From::Earlier)
}

/// The provider's row: `left` at the left, and the first of `right` that
/// fits, dim, at the right.
fn provider(name: &str, plan: Option<&str>, signed: &str, right: &[String], room: Room) -> Line {
    let mut line = Line::new(Tone::Strong, name);
    let blank = PROVIDER.saturating_sub(cells(&line.text, room.measure));
    line.push(Tone::Plain, &" ".repeat(blank));
    line.push(Tone::Dim, signed);
    if let Some(plan) = plan {
        line.push(Tone::Dim, &format!(" · {plan}"));
    }
    // A heading ends two cells inside the room it is given: the block's edge.
    let edged = Room {
        width: room.width.saturating_add(MARGIN),
        ..room
    };
    ended(line, right, edged)
}

/// The refusal for a limit, in the provider's words.
fn refusal(out: &mut Vec<Line>, about: &About, room: Room) {
    let Some((name, request, words)) = &about.refused else {
        return;
    };
    let head = crate::decide::escape(&format!("✗ request {request} of {name} refused:"));
    let words = crate::decide::escape(words);
    if (cells(&head, room.measure).saturating_add(cells(&words, room.measure))).saturating_add(1)
        <= room.width
    {
        let mut line = Line::new(Tone::Bad, head);
        line.push(Tone::Plain, &format!(" {words}"));
        out.push(line);
        return;
    }
    for text in [(Tone::Bad, head), (Tone::Plain, words)] {
        let rows = joined(&text.1, room.width, room.measure);
        out.extend((rows.into_iter()).map(|(joins, row)| Line::new(text.0, row).laid(0, joins)));
    }
}

/// The rows a response's headers stated, or that none did.
fn headers(out: &mut Vec<Line>, from: Option<&From<'_>>, about: &About, screen: usize, room: Room) {
    let clock = Clock {
        now: about.now,
        zone: about.zone,
    };
    let signed = match &about.sign_in {
        Some(SignIn::Plan { .. }) => "ChatGPT plan",
        _ => "API key",
    };
    let right = match from {
        Some(From::Request(name, request, stated)) => {
            let at = stamp(stated.at, about.now, about.zone);
            let which = format!("request {request} of {name} · {at}");
            let said = format!("as {} stated them with {which}", about.provider);
            vec![said, which, at]
        }
        Some(From::Earlier(stated)) => {
            let at = stamp(stated.at, about.now, about.zone);
            let which = format!("in an earlier session · {at}");
            let said = format!("as {} stated them {which}", about.provider);
            vec![said, which, at]
        }
        None => Vec::new(),
    };
    out.push(provider(about.provider, None, signed, &right, room));
    let Some(From::Request(_, _, stated) | From::Earlier(stated)) = from else {
        let none = match about.refused {
            Some(_) => "No response stated when it resets.",
            None => NOTHING,
        };
        dim(out, MARGIN, Tone::Dim, none, room);
        if let Some(page) = &about.key_page {
            dim(
                out,
                MARGIN,
                Tone::Dim,
                &format!("Your key's limits: {page}"),
                room,
            );
        }
        return;
    };
    let rows: Vec<Row> = (stated.windows.iter())
        .map(|window| Row::of(window, None, stated.at, clock))
        .collect();
    table(out, &rows, screen, room);
}

/// `b…@example.com`: enough to know one's own by.
fn masked(address: &str) -> String {
    let (name, domain) = address.split_once('@').unwrap_or((address, ""));
    let first: String = name.chars().take(1).collect();
    crate::decide::escape(&format!("{first}…@{domain}"))
}

/// The saved resets and the credits, under the windows' names.
fn extras(out: &mut Vec<Line>, said: &Asked, column: usize, clock: Clock, room: Room) {
    if let Some(saved) = &said.saved {
        let mut line = named("saved", column, room);
        let s = if saved.count == 1 { "" } else { "s" };
        line.push(Tone::Strong, &format!("{} reset{s}", saved.count));
        if let Some(expires) = saved.first_expires {
            let when = expiry(expires, clock.now, clock.zone);
            let first = if saved.count == 1 { "" } else { "the first " };
            line.push(Tone::Dim, &format!("  {first}expires {when}"));
        }
        out.push(fit_line(line, room));
    }
    if let Some(credits) = &said.credits {
        let mut line = named("credits", column, room);
        let text = match credits {
            Credits::Unlimited => "unlimited".to_owned(),
            Credits::Balance(balance) => format!("{} left", crate::decide::escape(balance)),
        };
        line.push(Tone::Strong, &text);
        out.push(fit_line(line, room));
    }
}

/// What Codex stated: the windows, the saved resets and the credits.
fn stated_by_codex(
    out: &mut Vec<Line>,
    (at, said): (u64, &Asked),
    about: &About,
    screen: usize,
    room: Room,
) {
    let clock = Clock {
        now: about.now,
        zone: about.zone,
    };
    let time = stamp(at, about.now, about.zone);
    let plan = said.plan.as_deref().map(|plan| {
        let mut letters = plan.chars();
        let first: String = letters
            .next()
            .into_iter()
            .flat_map(char::to_uppercase)
            .collect();
        crate::decide::escape(&format!("{first}{}", letters.as_str()))
    });
    let right = [format!("as Codex said · {time}"), format!("Codex, {time}")];
    out.push(provider(
        about.provider,
        plan.as_deref(),
        "ChatGPT plan",
        &right,
        room,
    ));
    let own = about.codex.as_ref().and_then(|codex| codex.own.as_ref());
    match (own, &said.account) {
        (Some(own), Some(theirs)) if !own.is(theirs) => {
            let text = format!(
                "the plan Codex is signed in to: {} · Writfold is signed in as {}",
                masked(&theirs.0),
                masked(&own.0)
            );
            dim(out, MARGIN, Tone::Warn, &text, room);
        }
        (Some(_), Some(_)) => {}
        _ => dim(
            out,
            MARGIN,
            Tone::Dim,
            "for the account Codex is signed in to",
            room,
        ),
    }
    // The longest stands first: the week before the five hours.
    let mut windows: Vec<_> = said.windows.iter().collect();
    windows.sort_by_key(|window| std::cmp::Reverse(window.length));
    let mut main: Vec<Row> = (windows.into_iter())
        .map(|window| Row::of(window, None, at, clock))
        .collect();
    let used_up = main.iter().any(Row::used_up);
    let more = said.more.len();
    if screen >= 80 {
        main.extend((said.more.iter()).map(|(name, w)| Row::of(w, Some(name), at, clock)));
    }
    if main.is_empty() {
        dim(out, MARGIN, Tone::Dim, "Codex stated no window.", room);
    }
    table(out, &main, screen, room);
    if screen < 80 && more > 0 {
        let s = if more == 1 { "" } else { "s" };
        let text = format!("{more} more limit{s} on a wider screen");
        dim(out, MARGIN, Tone::Dim, &text, room);
    }
    extras(out, said, column(&main, room), clock, room);
    if used_up && said.saved.is_some() {
        let next = "next: use a saved reset in ChatGPT";
        dim(out, MARGIN, Tone::Warn, next, room);
    }
}

/// On a plan: what Codex said, or why there is no number.
fn plan(out: &mut Vec<Line>, page: &str, about: &About, screen: usize, room: Room) {
    let codex = about.codex.as_ref();
    let answer = codex.and_then(|codex| codex.answer.as_ref());
    // Old numbers stay with their time, and what went wrong since is under.
    match codex.and_then(|codex| codex.stated.as_ref()) {
        Some((at, said)) => {
            stated_by_codex(out, (*at, said), about, screen, room);
            if matches!(answer, None | Some((_, Answer::Stated(_)))) {
                return;
            }
        }
        None => out.push(provider(about.provider, None, "ChatGPT plan", &[], room)),
    }
    let mut said = |tone, text: &str| dim(out, MARGIN, tone, text, room);
    let next = match answer.map(|(_, answer)| answer) {
        _ if codex.is_some_and(|codex| answer.is_none() && codex.asking) => {
            said(Tone::Dim, "asking Codex…");
            return;
        }
        Some(Answer::NotInstalled) => {
            let missing = format!(
                "{}'s Codex CLI knows what is left on a ChatGPT plan, and it is not installed.",
                about.provider
            );
            said(Tone::Warn, &missing);
            said(Tone::Warn, "next: install it, then run codex login");
            "or see"
        }
        Some(Answer::Inside) => {
            said(
                Tone::Warn,
                "A codex was found inside the project, and it is not run.",
            );
            let next = format!(
                "next: install {}'s Codex CLI outside it, then run codex login",
                about.provider
            );
            said(Tone::Warn, &next);
            "or see"
        }
        Some(Answer::SignedOut) => {
            said(Tone::Warn, "Codex is installed and not signed in.");
            said(Tone::Warn, "next: run codex login, then press r here");
            "or see"
        }
        Some(Answer::Silent { version, why }) => {
            let which = (version.as_ref())
                .map(|version| format!(" {}", crate::decide::escape(version)))
                .unwrap_or_default();
            let why = crate::decide::escape(why);
            said(Tone::Warn, &format!("Codex{which} did not say ({why})."));
            "see"
        }
        Some(Answer::Stated(_)) | None => "see",
    };
    said(Tone::Dim, &format!("{next} {page}"));
}

/// Today's requests and tokens, from the record of use.
fn today(about: &About, room: Room) -> Option<Line> {
    let super::Record::Read(past) = &about.record else {
        return None;
    };
    let day = past.days.get(&past.today)?;
    let mut line = Line::new(Tone::Strong, "Today");
    let blank = PROVIDER.saturating_sub(cells(&line.text, room.measure));
    line.push(Tone::Plain, &" ".repeat(blank));
    line.push(Tone::Strong, &day.requests.to_string());
    let s = if day.requests == 1 { "" } else { "s" };
    line.push(Tone::Dim, &format!(" request{s} answered  "));
    line.push(Tone::Strong, &super::session::short(day.tokens));
    line.push(Tone::Dim, " tokens");
    if about.today_providers.len() > 1 {
        let parts: Vec<String> = about
            .today_providers
            .iter()
            .map(|(name, count)| format!("{} {count}", crate::decide::escape(name)))
            .collect();
        let tail = format!("  {}", parts.join(" · "));
        if cells(&line.text, room.measure).saturating_add(cells(&tail, room.measure)) <= room.width
        {
            line.push(Tone::Dim, &tail);
        }
    }
    Some(fit_line(line, room))
}

/// The section and today's row, `room` wide, on a screen `screen` wide.
pub(super) fn rows(scene: &Scene, about: &About, screen: usize, room: Room) -> Vec<Line> {
    let blank = Line::new(Tone::Plain, "");
    let mut out = vec![Line::new(Tone::Strong, "What is left"), blank.clone()];
    if !about.providers.is_empty() {
        let clock = Clock {
            now: about.now,
            zone: about.zone,
        };
        for (idx, block) in about.providers.iter().enumerate() {
            if idx > 0 {
                out.push(blank.clone());
            }
            draw_provider_block(&mut out, block, clock, screen, room);
        }
        if let Some(today) = today(about, room) {
            out.push(blank);
            out.push(today);
        }
        return out;
    }
    let from = stated(scene, about);
    match &about.sign_in {
        None if from.is_none() => dim(&mut out, 0, Tone::Dim, "not signed in · /login", room),
        Some(SignIn::Plan { page }) => {
            refusal(&mut out, about, room);
            plan(&mut out, page, about, screen, room);
        }
        _ => {
            refusal(&mut out, about, room);
            headers(&mut out, from.as_ref(), about, screen, room);
        }
    }
    if let Some(today) = today(about, room) {
        out.push(blank);
        out.push(today);
    }
    out
}

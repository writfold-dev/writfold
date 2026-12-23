//! What each stage of the screen shows.
use super::{Card, Dialog, Held, Kind, Stage, card::host};
use writfold_harness_view::{
    line::Tone,
    login::{Item, Page},
};

fn say(tone: Tone, text: impl Into<String>) -> Item {
    Item::Text(tone, text.into())
}

fn choice(label: &str, note: impl Into<String>) -> Item {
    Item::Choice {
        label: label.to_owned(),
        note: note.into(),
    }
}

/// The key line of a step of `card`.
fn keys(card: &str, rest: &str) -> Vec<String> {
    vec![
        format!("login · {card} · {rest}"),
        format!("login · {rest}"),
    ]
}

const CHOOSE: &str = "↑↓ move · enter choose · esc back";

impl Dialog {
    /// The screen as it stands.
    pub fn page(&self) -> Page {
        let empty = Card {
            id: String::new(),
            row: writfold_harness_view::login::Provider {
                name: String::new(),
                state: writfold_harness_view::login::State::NotSignedIn,
                kind: String::new(),
                whose: String::new(),
                detail: Vec::new(),
                left: None,
            },
            ways: Vec::new(),
            held: Held::Nothing,
            here: false,
            file: String::new(),
        };
        let card = self.here().unwrap_or(&empty);
        let name = card.row.name.clone();
        let mut page = Page {
            crumbs: vec!["Login".to_owned()],
            items: Vec::new(),
            keys: keys(&name, CHOOSE),
        };
        if self.stage != Stage::List {
            page.crumbs.push(name.clone());
        }
        if let Some(asker) = &self.asker {
            page.items.extend([
                say(Tone::Warn, format!("{asker} is waiting for your answer")),
                Item::Gap,
            ]);
        }
        if let Some(note) = &self.note {
            page.items
                .extend([say(Tone::Warn, note.clone()), Item::Gap]);
        }
        match &self.stage {
            Stage::List => self.list_page(&mut page),
            Stage::Ways => ways_page(&mut page, card),
            Stage::Notice { way } => notice_page(&mut page, card, *way),
            Stage::Place { way } => {
                page.items
                    .extend([say(Tone::Strong, "Where is your account?"), Item::Gap]);
                let places = card.ways.get(*way).map_or(&[][..], |way| &way.places[..]);
                for (base, note) in places {
                    page.items.push(choice(&host(base), note.clone()));
                }
            }
            Stage::Key { way, base, refused } => {
                self.key_page(&mut page, card, (*way, base, refused.as_deref()));
            }
            Stage::Browser { link, url, opened } => {
                page.crumbs.extend(browser_crumb(card));
                browser_page(&mut page, &name, (link, url, *opened));
            }
            Stage::Paste { .. } => {
                page.crumbs.extend(browser_crumb(card));
                page.items.extend([
                    say(Tone::Plain, "Paste the whole address the browser ended on."),
                    Item::Gap,
                    Item::Masked {
                        label: "address".to_owned(),
                        typed: self.typed,
                    },
                ]);
                page.keys = keys(&name, "enter finishes · ctrl+u clears · esc gives up");
            }
            Stage::Wait(what) => {
                page.items.push(say(Tone::Amber, format!("✻ {what}")));
                if what.starts_with("checking") {
                    page.items.push(say(
                        Tone::Dim,
                        "one request for its list of models; it spends nothing",
                    ));
                }
                page.keys = keys(&name, "esc gives up");
            }
            Stage::Works { models } => self.works_page(&mut page, card, models),
            Stage::Silent(why) => {
                let at = card.ways.iter().find_map(|way| way.places.first());
                let at = at.map_or_else(|| name.clone(), |(base, _)| host(base));
                page.items.extend([
                    say(
                        Tone::Warn,
                        format!("! {at} did not check it: {why}. Stored, not checked."),
                    ),
                    say(
                        Tone::Warn,
                        "next: go on, and the first request will tell; or sign in again here",
                    ),
                    Item::Gap,
                    choice("Back to the providers", ""),
                ]);
            }
            Stage::SignOut => self.out_page(&mut page, card),
            Stage::Forbidden { code, said, base } => {
                let host = host(base);
                page.items.extend([
                    say(
                        Tone::Warn,
                        format!("! {host} would not list its models for this key ({code}):"),
                    ),
                    say(Tone::Plain, said.clone()),
                    Item::Gap,
                    say(
                        Tone::Strong,
                        "A restricted key may still make responses. Keep it, not checked?",
                    ),
                    Item::Gap,
                    choice("No", "store nothing"),
                    choice("Yes", "keep the key, not checked"),
                ]);
                let sends = if self.focus == 0 { "No" } else { "Yes" };
                page.keys = keys(
                    &name,
                    &format!("↑↓ move · enter sends {sends} · y yes · n no · esc no"),
                );
            }
        }
        page
    }

    fn list_page(&self, page: &mut Page) {
        for card in &self.cards {
            page.items
                .extend([Item::Provider(card.row.clone()), Item::Gap]);
        }
        page.items.push(say(
            Tone::Dim,
            "A key in the environment wins over a stored sign-in.",
        ));
        let stored = |card: &Card| matches!(card.held, Held::Plan | Held::Key);
        let out = self.cards.iter().any(stored);
        let full = "login · ↑↓ move · enter or a click opens · x signs out · esc back";
        let short = "login · ↑↓ move · enter or a click opens · esc back";
        page.keys = [out.then_some(full), Some(short)]
            .into_iter()
            .flatten()
            .map(str::to_owned)
            .collect();
    }

    fn key_page(&self, page: &mut Page, card: &Card, at: (usize, &str, Option<&str>)) {
        let (way, base, refused) = at;
        let way = card.ways.get(way);
        let host = host(base);
        page.crumbs.extend(way.map(|way| way.name.clone()));
        let made = way.and_then(|way| way.page.clone());
        if let Some(why) = refused {
            page.items.extend([
                say(Tone::Bad, format!("✗ {why}. Nothing was stored.")),
                say(
                    Tone::Warn,
                    "next: paste the whole key again, or make a new one",
                ),
                Item::Gap,
            ]);
        }
        if let Some(made) = made {
            page.items
                .extend([say(Tone::Dim, "Keys are made here:"), Item::Link(made)]);
        }
        if let Held::Environment(name) = &card.held {
            page.items.push(say(
                Tone::Warn,
                format!("{name} is set: it goes on being used in place of a stored key."),
            ));
        }
        page.items.extend([
            Item::Gap,
            Item::Masked {
                label: "key".to_owned(),
                typed: self.typed,
            },
            Item::Gap,
            say(
                Tone::Dim,
                format!(
                    "Kept in {}, readable only by you. Sent to {host} and nowhere else.",
                    card.file
                ),
            ),
        ]);
        page.items.extend(
            (way.and_then(|way| way.said.clone()))
                .into_iter()
                .map(|said| say(Tone::Dim, said)),
        );
        page.keys = keys(
            &card.row.name,
            "enter checks it · ctrl+u clears · esc gives up",
        );
    }

    fn works_page(&self, page: &mut Page, card: &Card, models: &[String]) {
        let count = models.len();
        let works = match card.held {
            Held::Plan => "signed in",
            Held::Key | Held::Environment(_) | Held::Nothing => "the key works",
        };
        let first = models.iter().map(|id| format!("{}/{id}", card.id));
        page.items.extend([
            say(Tone::Good, format!("✓ {works} · {count} models")),
            Item::Gap,
            Item::Models(first.take(3).collect(), count),
            Item::Gap,
            choice(
                "Back to the providers",
                format!("the session stays on {}", self.model),
            ),
            choice(
                "Choose a model",
                format!("opens /model at {}", card.row.name),
            ),
        ]);
    }

    fn out_page(&self, page: &mut Page, card: &Card) {
        let name = &card.row.name;
        let removed = match card.held {
            Held::Plan => format!("The sign-in is removed from this machine and ended at {name}."),
            Held::Key | Held::Environment(_) | Held::Nothing => {
                "The key is removed from this machine.".to_owned()
            }
        };
        page.items.extend([
            say(Tone::Strong, format!("Sign out of {name}? {removed}")),
            Item::Gap,
        ]);
        if card.here {
            page.items.extend([
                say(
                    Tone::Warn,
                    format!(
                        "The session's model is on {name}. The next request will fail until you choose another model or sign in again."
                    ),
                ),
                Item::Gap,
            ]);
        }
        page.items.extend([
            choice("No", "stay signed in"),
            choice("Yes", format!("sign out of {name}; the others stay")),
        ]);
        let sends = if self.focus == 0 { "No" } else { "Yes" };
        page.keys = keys(
            name,
            &format!("↑↓ move · enter sends {sends} · y yes · n no · esc no"),
        );
    }
}

fn browser_crumb(card: &Card) -> Option<String> {
    let way = card.ways.iter().find(|way| way.kind == Kind::Browser);
    way.map(|way| way.name.clone())
}

fn ways_page(page: &mut Page, card: &Card) {
    let name = &card.row.name;
    let now = match &card.held {
        Held::Plan => Some(format!(
            "Signed in with your {} as {}. A provider has one sign-in at a time.",
            card.row.kind, card.row.whose
        )),
        Held::Key => Some(format!(
            "Signed in with an API key ({}). A provider has one sign-in at a time.",
            card.row.whose
        )),
        Held::Environment(var) => Some(format!(
            "{var} is set: {name} uses it in place of anything stored here."
        )),
        Held::Nothing => None,
    };
    if let Some(now) = now {
        page.items.extend([say(Tone::Dim, now), Item::Gap]);
    }
    for way in &card.ways {
        page.items.push(choice(&way.label, way.note.clone()));
    }
}

fn notice_page(page: &mut Page, card: &Card, way: usize) {
    let way = card.ways.get(way);
    page.crumbs.extend(way.map(|way| way.name.clone()));
    let Some(notice) = way.and_then(|way| way.notice.as_ref()) else {
        return;
    };
    for line in &notice.lines {
        page.items
            .extend([say(Tone::Plain, line.clone()), Item::Gap]);
    }
    page.items
        .extend([Item::Link(notice.page.clone()), Item::Gap]);
    page.items.push(choice("Not now", "nothing is changed"));
    if let Some(other) = notice.instead.and_then(|at| card.ways.get(at)) {
        let label = format!("Use the {} key instead", other.note);
        page.items.push(choice(&label, "no such limit"));
    }
    page.items.push(choice(
        "Use my plan key anyway",
        "the key is asked for next",
    ));
    page.keys = keys(&card.row.name, "↑↓ move · enter choose · esc not now");
}

fn browser_page(page: &mut Page, name: &str, (link, url, opened): (&str, &str, bool)) {
    let first = if opened {
        format!("Your browser is open at {name}. Finish there: this screen goes on by itself.")
    } else {
        format!(
            "No browser could be opened. Open the link below to finish at {name}: this screen goes on by itself."
        )
    };
    page.items.extend([
        say(Tone::Plain, first),
        Item::Gap,
        say(Tone::Amber, "✻ waiting for the browser…"),
        Item::Gap,
        say(Tone::Dim, "If no page opened, use this link:"),
        Item::Link(url.to_owned()),
        say(Tone::Dim, "or, in a browser on this machine:"),
        Item::Link(link.to_owned()),
        Item::Gap,
        choice("Copy the link", "in one piece"),
        choice("Open the browser again", ""),
        choice(
            "Paste the address",
            "where the browser ended, if it is on another machine",
        ),
    ]);
    page.keys = keys(
        name,
        "↑↓ move · enter choose · esc gives up, and nothing is changed",
    );
}

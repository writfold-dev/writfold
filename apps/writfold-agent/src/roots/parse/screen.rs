//! `[screen]` table reader for `harness.toml` (#1677).
use super::super::{Declared, Screen};
use super::raw_value;
use super::tables::reject_unknown;
use writfold_sources::defs::{Check, Field, Value};

fn read_screen_bell(c: &mut Check<'_>, screen: &mut Screen) {
    let Some((val, span)) = raw_value(c, "bell") else {
        return;
    };
    match val {
        Value::Bool(true) => screen.bell = writfold_harness_view::presence::Bell::All,
        Value::Bool(false) => screen.bell = writfold_harness_view::presence::Bell::Off,
        Value::Str(t) if t.text == "asking" => {
            screen.bell = writfold_harness_view::presence::Bell::Asking;
        }
        _ => {
            c.error(
                "key.value",
                Some(span),
                "`bell` is true, false or \"asking\"".into(),
            );
        }
    }
}

fn read_screen_choice(
    c: &mut Check<'_>,
    key: &str,
    yes: &str,
    no: &str,
    msg: &str,
) -> Option<bool> {
    let Field::Got(v) = c.text(key) else {
        return None;
    };
    match v.str() {
        w if w == yes => Some(true),
        w if w == no => Some(false),
        _ => {
            c.error("key.value", Some(v.span), msg.into());
            None
        }
    }
}

pub(super) fn read_screen(check: &mut Check<'_>, declared: &mut Declared, at: usize, line: usize) {
    check.within(at, "`[screen]`", |c| {
        let allowed = [
            "mode", "theme", "bell", "mouse", "tips", "motion", "markdown", "moves", "account",
        ];
        reject_unknown(c, &allowed, "screen");
        let mut screen = Screen::default();
        let first_line = c
            .doc
            .entries
            .first()
            .and_then(|e| usize::try_from(c.sink.at(e.key.span).line).ok())
            .unwrap_or(line);
        if let Some(full) = read_screen_choice(
            c,
            "mode",
            "full",
            "inline",
            "`mode` is \"full\" or \"inline\"",
        ) {
            screen.full = full;
        }
        if let Some(light) = read_screen_choice(
            c,
            "theme",
            "light",
            "dark",
            "`theme` is \"dark\" or \"light\"",
        ) {
            screen.light = light;
        }
        read_screen_bell(c, &mut screen);
        for (key, target) in [
            ("mouse", &mut screen.mouse),
            ("tips", &mut screen.tips),
            ("motion", &mut screen.motion),
            ("markdown", &mut screen.markdown),
            ("moves", &mut screen.moves),
            ("account", &mut screen.account),
        ] {
            if let Field::Got(b) = c.flag(key) {
                *target = b.value;
            }
        }
        declared.screen = Some((screen, first_line));
    });
}

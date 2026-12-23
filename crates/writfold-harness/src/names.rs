//! A model's name among several providers (#1119): `provider/id`. Read and
//! written by `native::provider` (#1118), so the name shown is the name sent.
//! `known` is the providers' ids, as the host told them; with none, a name is
//! left as it is.
use writfold_core::native::provider;

fn bytes(known: &[String]) -> Vec<Vec<u8>> {
    known.iter().map(|one| one.as_bytes().to_vec()).collect()
}

/// The provider a name means, and the id: a bare name means `session`'s.
pub fn read(name: &str, known: &[String], session: &str) -> (String, String) {
    let at = known.iter().position(|one| one == session);
    let named = provider::split(name.as_bytes(), &bytes(known), at.unwrap_or(known.len()));
    let by = known.get(named.provider).map_or(session, String::as_str);
    // The id is cut at a `/`, so it is text still.
    (
        by.to_owned(),
        String::from_utf8_lossy(&named.id).into_owned(),
    )
}

/// The name in full, as a journal holds it.
pub fn full(name: &str, known: &[String], session: &str) -> String {
    if known.is_empty() {
        return name.to_owned();
    }
    let (by, id) = read(name, known, session);
    String::from_utf8_lossy(&provider::show(by.as_bytes(), id.as_bytes())).into_owned()
}

/// The name as a screen shows it while `session` is the session's provider:
/// its own prefix is dropped where that reads back the same.
pub fn short(name: &str, known: &[String], session: &str) -> String {
    if known.is_empty() {
        return name.to_owned();
    }
    let (by, id) = read(name, known, session);
    let shown = provider::short(by.as_bytes(), id.as_bytes(), &bytes(known), by == session);
    String::from_utf8_lossy(&shown).into_owned()
}

/// For a name whose prefix is no provider's: the provider it is close to, to
/// ask whether that was meant.
pub fn near<'a>(name: &str, known: &'a [String]) -> Option<(&'a str, String)> {
    let (prefix, id) = name.split_once('/')?;
    if known.iter().any(|one| one == prefix) {
        return None;
    }
    let close = |one: &&'a String| one_off(&prefix.to_ascii_lowercase(), one);
    let found = known.iter().find(close)?;
    Some((found.as_str(), id.to_owned()))
}

/// Whether `a` is `b` but for one letter added, dropped or changed.
fn one_off(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let same_from = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let rest = |text: &[char], skip: usize| {
        text.get(same_from.saturating_add(skip)..)
            .map(<[char]>::to_vec)
    };
    match a.len().abs_diff(b.len()) {
        0 => rest(&a, 1) == rest(&b, 1),
        1 if a.len() > b.len() => rest(&a, 1) == rest(&b, 0),
        1 => rest(&a, 0) == rest(&b, 1),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Vec<String> {
        vec!["openai".to_owned(), "kimi".to_owned()]
    }

    #[test]
    fn a_bare_name_is_the_session_s_and_is_shown_bare() {
        let known = known();
        assert_eq!(full("k3", &known, "kimi"), "kimi/k3");
        assert_eq!(full("kimi/k3", &known, "openai"), "kimi/k3");
        assert_eq!(full("meta/llama", &known, "openai"), "openai/meta/llama");
        assert_eq!(short("openai/gpt", &known, "openai"), "gpt");
        assert_eq!(short("gpt", &known, "openai"), "gpt");
        assert_eq!(short("kimi/k3", &known, "openai"), "kimi/k3");
        assert_eq!(short("openai/kimi/x", &known, "openai"), "openai/kimi/x");
        assert_eq!(full("k3", &[], "openai"), "k3");
        assert_eq!(short("openai/gpt", &[], "openai"), "openai/gpt");
    }

    #[test]
    fn a_prefix_one_letter_off_is_asked_about() {
        let known = known();
        for typed in ["kimmi/k3", "kim/k3", "kimj/k3", "Kimi/k3"] {
            assert_eq!(
                near(typed, &known),
                Some(("kimi", "k3".to_owned())),
                "{typed}"
            );
        }
        for typed in ["kimi/k3", "meta/llama", "k3", "ki/k3"] {
            assert_eq!(near(typed, &known), None, "{typed}");
        }
    }
}

//! What each redaction rule finds. A stretch of text is read as words
//! between spaces, quotes and brackets; a rule answers with the first thing
//! it would replace.
use super::redact::Known;

/// A stretch of a text to replace.
pub(super) struct Hit {
    pub start: usize,
    pub end: usize,
    pub kind: &'static str,
    pub original: String,
    pub ext: Option<&'static str>,
}

/// File extensions a placeholder keeps, so a repro still reads; a bare word
/// that ends in one is a file.
pub(super) const EXTENSIONS: [&str; 30] = [
    "c", "cpp", "csv", "go", "h", "hpp", "html", "java", "js", "json", "jsonl", "jsx", "kt",
    "lean", "lock", "log", "md", "php", "py", "rb", "rs", "scala", "sh", "sql", "swift", "toml",
    "ts", "tsx", "yaml", "yml",
];

/// Slash words of plain English and of receipts, which are not paths.
const NOT_PATHS: [&str; 8] = [
    "and/or",
    "either/or",
    "i/o",
    "input/output",
    "n/a",
    "on/off",
    "read/write",
    "yes/no",
];

/// Endings that make a dotted word a host name.
const TOP_LEVEL: [&str; 24] = [
    "ai", "app", "cloud", "co", "com", "corp", "de", "dev", "edu", "eu", "example", "fr", "gov",
    "internal", "io", "lan", "local", "net", "nl", "org", "test", "uk", "us", "xyz",
];

/// How a key or a token starts.
const SECRETS: [&str; 9] = [
    "sk-",
    "ghp_",
    "gho_",
    "ghs_",
    "ghr_",
    "ghu_",
    "github_pat_",
    "xoxb-",
    "xoxp-",
];

/// Words after which the next word is a secret.
const SCHEMES: [&str; 3] = ["bearer", "basic", "token"];

/// Names whose value, after `:` or `=`, is a secret.
const KEYS: [&str; 7] = [
    "api-key", "api_key", "apikey", "password", "passwd", "secret", "token",
];

/// The words of a text with where each starts: what stands between spaces,
/// quotes, brackets, `=`, commas, semicolons and bars.
fn words(text: &str) -> impl Iterator<Item = (usize, &str)> {
    let cut = |c: char| c.is_whitespace() || "\"'`()[]{}<>,;|=".contains(c);
    let mut at = 0;
    text.split_inclusive(cut).filter_map(move |part| {
        let start = at;
        at += part.len();
        let word = part.strip_suffix(cut).unwrap_or(part);
        let word = word.trim_end_matches(['.', ':', '!', '?']);
        (!word.is_empty()).then_some((start, word))
    })
}

fn hit(start: usize, text: &str, kind: &'static str) -> Hit {
    Hit {
        start,
        end: start + text.len(),
        kind,
        original: text.to_owned(),
        ext: None,
    }
}

/// The first word `is` takes, as a hit of `kind`.
fn word(text: &str, kind: &'static str, is: impl Fn(&str) -> bool) -> Option<Hit> {
    words(text)
        .find(|w| is(w.1))
        .map(|(at, w)| hit(at, w, kind))
}

fn key_shaped(word: &str) -> bool {
    SECRETS.iter().any(|s| word.contains(s))
        || (word.starts_with("eyJ") && word.matches('.').count() == 2)
        || (word.len() == 20
            && word.starts_with("AKIA")
            && word
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
}

/// A key or a token by its shape, or by what stands before it.
pub(super) fn secret(text: &str, _: &Known) -> Option<Hit> {
    let mut before = String::new();
    for (at, w) in words(text) {
        let lower = w.to_lowercase();
        let named = |k: &&str| before.ends_with(*k);
        // `key: value` and `key=value`: the word before names the value.
        let gap = text[..at].trim_end();
        let assigned = (gap.ends_with(':') || gap.ends_with('=')) && KEYS.iter().any(named);
        let schemed = SCHEMES.contains(&before.as_str()) && w.len() >= 8;
        if key_shaped(w) || assigned && !SCHEMES.contains(&lower.as_str()) || schemed {
            return Some(hit(at, w, "secret"));
        }
        // `key:value` in one word.
        if let Some((name, value)) = w.split_once(':')
            && !value.is_empty()
            && KEYS.iter().any(|k| name.to_lowercase().ends_with(k))
        {
            return Some(hit(at + name.len() + 1, value, "secret"));
        }
        before = lower;
    }
    None
}

/// A URL or a Git remote: its sign-in is a secret; then a known remote is
/// one placeholder, and any other keeps its scheme and hides where it goes.
pub(super) fn url(text: &str, known: &Known) -> Option<Hit> {
    words(text).find_map(|(at, w)| {
        let scp = w.split_once('@').is_some_and(|(_, rest)| {
            rest.split_once(':')
                .is_some_and(|(host, path)| host.contains('.') && path.contains('/'))
        });
        let scheme = w.find("://");
        if scheme.is_none() && !scp {
            return None;
        }
        if scp || known.remotes.iter().any(|r| r.eq_ignore_ascii_case(w)) {
            return Some(hit(at, w, "remote"));
        }
        // From the end: what stands before keeps its scheme, so that the
        // next pass still reads it as a URL.
        let from = scheme.map_or(0, |i| i + 3);
        let authority = w[from..].split('/').next().unwrap_or_default();
        let (signin, host) = authority
            .rsplit_once('@')
            .map_or((None, authority), |(s, h)| (Some(s), h));
        let slash = from + authority.len() + 1;
        if let Some(path) = w.get(slash..).filter(|p| !p.is_empty()) {
            return Some(filed(at + slash, path));
        }
        let name = host.split(':').next().unwrap_or_default();
        if !name.is_empty() && !local(name) {
            return Some(hit(at + from + authority.len() - host.len(), name, "host"));
        }
        signin.map(|s| hit(at + from, s, "secret"))
    })
}

fn local(host: &str) -> bool {
    host == "localhost" || host.starts_with("127.") || host == "0.0.0.0" || host == "[::1]"
}

fn extension(word: &str) -> Option<&'static str> {
    let (stem, ext) = word.rsplit_once('.')?;
    let ext = EXTENSIONS.iter().find(|e| e.eq_ignore_ascii_case(ext))?;
    (!stem.is_empty()).then_some(*ext)
}

/// A path hit, without a `:line:column` after it.
fn filed(start: usize, word: &str) -> Hit {
    let mut path = word;
    while let Some((head, tail)) = path.rsplit_once(':')
        && !tail.is_empty()
        && tail.bytes().all(|b| b.is_ascii_digit())
    {
        path = head;
    }
    Hit {
        ext: extension(path),
        ..hit(start, path, "path")
    }
}

fn path_shaped(word: &str) -> bool {
    let rooted = ["/", "~/", "./", "../", "\\\\"]
        .iter()
        .any(|p| word.starts_with(p));
    let drive = word.get(1..3) == Some(":\\") || word.get(1..3) == Some(":/");
    let parts = word.split(['/', '\\']).count() > 1
        && word.chars().any(char::is_alphabetic)
        && !NOT_PATHS.iter().any(|n| n.eq_ignore_ascii_case(word));
    let filed = extension(word.split(':').next().unwrap_or_default()).is_some();
    word.len() > 1 && !word.contains("://") && (rooted || drive || parts || filed)
}

/// A path, or a bare file name. A quoted stretch that starts as a path does
/// is one path, spaces and all.
pub(super) fn path(text: &str, _: &Known) -> Option<Hit> {
    let quoted = ['"', '\'', '`'].iter().find_map(|q| {
        let mut parts = text.split(*q);
        let mut at = parts.next()?.len() + 1;
        while let (Some(inner), Some(after)) = (parts.next(), parts.next()) {
            let spaced = inner.contains(' ');
            let rooted = ["/", "~/", "./", "../"]
                .iter()
                .any(|p| inner.starts_with(p))
                || inner.get(1..3) == Some(":\\");
            if spaced && rooted {
                return Some(filed(at, inner));
            }
            at += inner.len() + after.len() + 2;
        }
        None
    });
    quoted.or_else(|| {
        words(text)
            .find(|w| path_shaped(w.1) && !w.1.contains('@'))
            .map(|(at, w)| filed(at, w))
    })
}

/// Where `name` stands in `text`, in any case. A name shorter than five
/// characters must stand alone.
fn stands(text: &str, name: &str) -> Option<(usize, usize)> {
    let lower = |c: char| c.to_lowercase().next().unwrap_or(c);
    let alone = name.chars().count() < 5;
    text.char_indices().find_map(|(start, _)| {
        let mut rest = text[start..].chars();
        let mut end = start;
        for wanted in name.chars() {
            let got = rest.next().filter(|c| lower(*c) == lower(wanted))?;
            end += got.len_utf8();
        }
        let free = |c: Option<char>| !c.is_some_and(char::is_alphanumeric);
        let apart = free(text[..start].chars().next_back()) && free(rest.next());
        (!alone || apart).then_some((start, end))
    })
}

/// Something this machine knows: the longest name first, so that a name that
/// holds another goes whole.
pub(super) fn known(text: &str, known: &Known) -> Option<Hit> {
    let lists = [
        ("record", &known.records),
        ("branch", &known.branches),
        ("remote", &known.remotes),
        ("name", &known.names),
    ];
    let mut names: Vec<(&'static str, &String)> = lists
        .into_iter()
        .flat_map(|(kind, list)| list.iter().map(move |n| (kind, n)))
        .filter(|(_, n)| !n.trim().is_empty())
        .collect();
    names.sort_by_key(|(_, n)| std::cmp::Reverse(n.len()));
    names.into_iter().find_map(|(kind, name)| {
        let (start, end) = stands(text, name)?;
        Some(hit(start, &text[start..end], kind))
    })
}

pub(super) fn email(text: &str, _: &Known) -> Option<Hit> {
    word(text, "email", |w| {
        w.split_once('@')
            .is_some_and(|(user, host)| !user.is_empty() && host.contains('.'))
    })
}

/// An address of another machine.
pub(super) fn address(text: &str, _: &Known) -> Option<Hit> {
    words(text).find_map(|(at, w)| {
        let bare = w.split('/').next().unwrap_or_default();
        let parts: Vec<&str> = bare.split(['.', ':']).collect();
        let four = bare.matches('.').count() == 3
            && parts.len() >= 4
            && parts[..4].iter().all(|p| p.parse::<u8>().is_ok());
        let six = bare.matches(':').count() >= 2
            && bare.chars().all(|c| c.is_ascii_hexdigit() || c == ':')
            && (bare.contains("::") || bare.chars().any(|c| c.is_ascii_alphabetic()))
            && bare.chars().any(|c| c.is_ascii_digit());
        let found = if four { bare.split(':').next()? } else { bare };
        ((four || six) && !local(found) && found != "::1").then(|| hit(at, found, "ip"))
    })
}

pub(super) fn uuid(text: &str, _: &Known) -> Option<Hit> {
    word(text, "id", |w| {
        let lengths = w.split('-').map(str::len);
        lengths.eq([8, 4, 4, 4, 12]) && w.chars().all(|c| c == '-' || c.is_ascii_hexdigit())
    })
}

/// A host name: labels joined by dots, ending as a domain does.
pub(super) fn host(text: &str, _: &Known) -> Option<Hit> {
    words(text).find_map(|(at, w)| {
        let name = w.split(':').next().unwrap_or_default();
        let (_, top) = name.rsplit_once('.')?;
        let labels = name
            .split('.')
            .all(|l| !l.is_empty() && l.chars().all(|c| c.is_alphanumeric() || c == '-'));
        (labels && TOP_LEVEL.iter().any(|t| t.eq_ignore_ascii_case(top)))
            .then(|| hit(at, name, "host"))
    })
}

/// A long run of letters and digits that names something: a hash, a key, an
/// account.
pub(super) fn opaque(text: &str, _: &Known) -> Option<Hit> {
    let part = |c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-');
    let mut at = 0;
    text.split_inclusive(part).find_map(|piece| {
        let start = at;
        at += piece.len();
        let run = piece.strip_suffix(part).unwrap_or(piece);
        let digits = run.chars().filter(char::is_ascii_digit).count();
        let mixed = digits >= 3 && run.chars().any(|c| c.is_ascii_alphabetic());
        (run.len() >= 16 && (mixed || digits == run.len())).then(|| hit(start, run, "id"))
    })
}

//! Where a sign-in may be kept: one list and one judgement, for a session
//! approval of folders (#981) and for the offer of a tool root (#956).
use std::path::{Path, PathBuf};

/// Places under the home folder that may hold a sign-in; one under
/// `.config` is looked for under `$XDG_CONFIG_HOME` too. The operator's
/// `[run] signin` adds to them; nothing removes one. The guide lists the
/// same (tested). A session approval for folders (#981) and the offer of a
/// tool root (#956) both ask here.
pub const SIGNIN: [&str; 33] = [
    ".aws",
    ".azure",
    ".cargo/credentials",
    ".cargo/credentials.toml",
    ".claude",
    ".claude.json",
    ".codex",
    ".config/age",
    ".config/chromium",
    ".config/containers",
    ".config/gcloud",
    ".config/gh",
    ".config/git/credentials",
    ".config/google-chrome",
    ".config/hub",
    ".config/op",
    ".config/sops",
    ".config/writfold",
    ".docker",
    ".gem/credentials",
    ".git-credentials",
    ".gnupg",
    ".kube",
    ".local/share/keyrings",
    ".m2/settings.xml",
    ".mozilla",
    ".netrc",
    ".npmrc",
    ".password-store",
    ".pgpass",
    ".pypirc",
    ".ssh",
    ".terraform.d",
];

/// Whether `folder` may hold a sign-in: it is one of `places`, lies under
/// one, or holds one that is there.
pub fn holds_signin(folder: &Path, places: &[PathBuf]) -> bool {
    places.iter().any(|place| {
        let real = std::fs::canonicalize(place);
        let at = real.as_ref().unwrap_or(place);
        folder.starts_with(place)
            || folder.starts_with(at)
            || (real.is_ok() && at.starts_with(folder))
    })
}

/// The places, with the ones the operator added.
pub fn places(home: Option<&Path>, added: &[PathBuf]) -> Vec<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    let mut all = added.to_vec();
    for place in SIGNIN {
        all.extend(home.map(|home| home.join(place)));
        let under = place.strip_prefix(".config/");
        all.extend(config.iter().zip(under).map(|(dir, rest)| dir.join(rest)));
    }
    all
}

/// Whether `folder` is never offered as a tool root. A root is kept past the
/// session and later files land in it, so this is the wider answer: all of
/// the configuration folder is barred, and so is a folder that would hold a
/// place that is not there yet.
pub fn bars_a_root(folder: &Path, home: &Path, added: &[PathBuf]) -> bool {
    let mut all = places(Some(home), added);
    all.push(home.join(".config"));
    all.extend(std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from));
    let real = |place: &PathBuf| std::fs::canonicalize(place).unwrap_or_else(|_| place.clone());
    let all: Vec<PathBuf> = all.iter().map(real).chain(all.iter().cloned()).collect();
    holds_signin(folder, &all) || all.iter().any(|place| place.starts_with(folder))
}

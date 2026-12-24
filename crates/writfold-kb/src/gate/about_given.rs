//! What one `gate run` is given (#1215): each file is read once, the bytes
//! that are digested are the bytes copied for the command, and `gate verify`
//! hands the command the recorded ones again.
use super::about::{Flags, Value, Values, check_text, flags, names, refused, split};
use super::def::Definition;
use super::receipt::sha;
use crate::error::Result;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The most bytes of a file.
const MAX_FILE: u64 = 1 << 20;
/// The directory of a receipt's local directory that holds the copies.
pub const COPIES: &str = "about";

/// One file as it was read.
#[derive(Clone, Debug)]
pub struct Loaded {
    pub shown: String,
    pub bytes: Vec<u8>,
    pub digest: String,
}

/// Why the file at `path` cannot be taken, or its bytes.
fn read_regular(path: &Path) -> std::result::Result<Vec<u8>, String> {
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("it is not a regular file".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_FILE.saturating_add(1)).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    match u64::try_from(bytes.len()) {
        Ok(n) if n <= MAX_FILE => Ok(bytes),
        _ => Err("it is larger".into()),
    }
}

/// The name a receipt gives the file at `path`: inside the repository its
/// path there, else its name alone, so no home directory is published.
fn shown_file(path: &Path, top: &Path) -> Option<String> {
    let real = std::fs::canonicalize(path).ok()?;
    let inside = std::fs::canonicalize(top)
        .ok()
        .and_then(|top| real.strip_prefix(top).ok().map(Path::to_path_buf));
    let shown = inside.or_else(|| real.file_name().map(PathBuf::from))?;
    shown
        .to_str()
        .filter(|s| !s.chars().any(char::is_control))
        .map(str::to_owned)
}

/// Read the file `--about name=given` names, once.
pub fn load(name: &str, given: &str, cwd: &Path, top: &Path) -> Result<Loaded> {
    let path = cwd.join(given);
    let fault = |why: &str| {
        refused(format!(
            "--about {name}: {given:?} is not a regular file of at most 1 MiB ({why})"
        ))
    };
    if given.is_empty() {
        return Err(fault("no path is given"));
    }
    let bytes = read_regular(&path).map_err(|why| fault(&why))?;
    let shown =
        shown_file(&path, top).ok_or_else(|| fault("its name is not one line of UTF-8 text"))?;
    let digest = sha(&bytes);
    Ok(Loaded {
        shown,
        bytes,
        digest,
    })
}

impl Loaded {
    fn value(&self) -> Result<Value> {
        Ok(Value::File {
            file: self.shown.clone(),
            bytes: u64::try_from(self.bytes.len())
                .map_err(|e| refused(format!("a file is too large ({e})")))?,
            digest: self.digest.clone(),
        })
    }
}

fn article(name: &str) -> String {
    let a = if name.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    format!("{a} {name}")
}

/// What one `gate run` is about: what the receipt records, and the bytes to
/// copy for the command.
pub struct Given {
    pub values: Values,
    copies: Vec<(String, Vec<u8>)>,
}

/// The usage of a run of `d`, with every name to fill in.
pub fn usage(d: &Definition) -> String {
    format!("writfold kb gate run {}{}", d.id, flags(d, None))
}

fn all_given(d: &Definition, given: &Flags) -> Result<()> {
    if let Some((name, _)) = given.iter().find(|(n, _)| !names(d).any(|d| d == n)) {
        return Err(refused(format!(
            "gate {} declares no about named {name}",
            d.id
        )));
    }
    if names(d).all(|name| given.iter().any(|(n, _)| n == name)) {
        return Ok(());
    }
    let mut wanted: Vec<String> = names(d).map(|n| article(n)).collect();
    let last = wanted.pop().unwrap_or_default();
    let wanted = match wanted.is_empty() {
        true => last,
        false => format!("{} and {last}", wanted.join(", ")),
    };
    let them = if names(d).count() == 1 { "it" } else { "them" };
    Err(refused(format!(
        "not run: gate {} is about {wanted}; name {them}: {}",
        d.id,
        usage(d)
    )))
}

/// Read and check what a run of `d` is given. `None` when `d` declares no
/// name and none is given. Nothing is written.
pub fn read(d: &Definition, given: &[String], cwd: &Path, top: &Path) -> Result<Option<Given>> {
    let given = split(given)?;
    all_given(d, &given)?;
    if !d.declares_about() {
        return Ok(None);
    }
    let mut values = Values::new();
    let mut copies = Vec::new();
    for (name, value) in &given {
        if d.about.contains(name) {
            values.insert(name.clone(), Value::Text(check_text(name, value)?));
        } else {
            let loaded = load(name, value, cwd, top)?;
            values.insert(name.clone(), loaded.value()?);
            copies.push((name.clone(), loaded.bytes));
        }
    }
    Ok(Some(Given { values, copies }))
}

impl Given {
    /// Write the read-only copy of each file under `local`, and return what
    /// each `{about.NAME}` expands to.
    pub fn place(&self, local: &Path) -> Result<Vec<(String, String)>> {
        let dir = local.join(COPIES);
        let mut out = Vec::new();
        for (name, value) in &self.values {
            if let Value::Text(text) = value {
                out.push((name.clone(), text.clone()));
            }
        }
        for (name, bytes) in &self.copies {
            std::fs::create_dir_all(&dir)?;
            let path = dir.join(name);
            out.push((name.clone(), write_once(&path, bytes)?));
        }
        Ok(out)
    }

    /// The name of the first copy under `local` that no longer holds the
    /// recorded bytes, or cannot be read.
    pub fn changed(&self, local: &Path) -> Option<String> {
        (self.values.iter()).find_map(|(name, value)| match value {
            Value::Text(_) => None,
            Value::File { digest, .. } => {
                let now = read_regular(&local.join(COPIES).join(name)).map(|b| sha(&b));
                (now.as_ref() != Ok(digest)).then(|| name.clone())
            }
        })
    }
}

/// What `gate verify` hands the command again: the recorded text values,
/// and each file's recorded bytes, from the receipt's local copy under
/// `copies` or from `--about NAME=FILE`. `None` when some file's bytes are
/// not here.
pub fn again(
    values: Option<&Values>,
    copies: Option<&Path>,
    given: &[String],
    cwd: &Path,
) -> Result<Option<Given>> {
    let given = split(given)?;
    let recorded = values.cloned().unwrap_or_default();
    if let Some((name, _)) = given
        .iter()
        .find(|(n, _)| !matches!(recorded.get(n), Some(Value::File { .. })))
    {
        return Err(refused(format!(
            "--about {name}: gate verify takes only a file the receipt records under that name"
        )));
    }
    let mut out = Vec::new();
    for (name, value) in &recorded {
        let Value::File { digest, .. } = value else {
            continue;
        };
        let kept = copies.and_then(|dir| read_regular(&dir.join(name)).ok());
        let bytes = match kept.filter(|b| sha(b) == *digest) {
            Some(bytes) => Some(bytes),
            None => match given.iter().find(|(n, _)| n == name) {
                Some((_, path)) => {
                    Some(load(name, path, cwd, cwd)?.bytes).filter(|b| sha(b) == *digest)
                }
                None => None,
            },
        };
        let Some(bytes) = bytes else {
            return Ok(None);
        };
        out.push((name.clone(), bytes));
    }
    Ok(Some(Given {
        values: recorded,
        copies: out,
    }))
}

/// A new read-only file of `bytes`, and its path.
fn write_once(path: &Path, bytes: &[u8]) -> Result<String> {
    use std::os::unix::fs::PermissionsExt;
    // A copy left by an earlier attempt under this name is replaced.
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
        _ => {}
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    file.write_all(bytes)?;
    file.set_permissions(std::fs::Permissions::from_mode(0o400))?;
    path.to_str()
        .map(str::to_owned)
        .ok_or_else(|| refused("the KB's Git directory is not a UTF-8 path".into()))
}

//! The credential file: `$XDG_CONFIG_HOME/writfold/auth.json`, else
//! `~/.config/writfold/auth.json`, mode 0600 in a 0700 directory, an object
//! keyed by provider ID, written whole to a sibling file and renamed over the
//! old one. Never inside a project or under a `.git` directory.
use super::credential::Credential;
use serde_json::{Map, Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};

const VERSION: u64 = 1;

#[derive(Clone, Debug)]
pub struct Store {
    path: PathBuf,
}

/// The standard place from `XDG_CONFIG_HOME` and `HOME` (absolute paths only).
pub fn standard_path(xdg: Option<PathBuf>, home: Option<PathBuf>) -> Option<PathBuf> {
    let base = match xdg {
        Some(dir) if dir.is_absolute() => dir,
        _ => home.filter(|dir| dir.is_absolute())?.join(".config"),
    };
    Some(base.join("writfold").join("auth.json"))
}

fn io_why(what: &str, why: &std::io::Error) -> String {
    format!("cannot {what} the credential file: {}", why.kind())
}

impl Store {
    pub fn at(path: PathBuf) -> Self {
        Store { path }
    }

    /// The standard place, or `None` when neither variable names one.
    pub fn standard() -> Option<Self> {
        let var = |name| std::env::var_os(name).map(PathBuf::from);
        standard_path(var("XDG_CONFIG_HOME"), var("HOME")).map(Store::at)
    }

    #[cfg(test)]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Refuse a place a credential must never be: under `.git`, or under the
    /// project the session works on.
    pub fn outside(&self, project: Option<&Path>) -> Result<(), String> {
        let in_git = (self.path.components()).any(|part| part.as_os_str() == ".git");
        let in_project = project.is_some_and(|root| self.path.starts_with(root));
        if in_git || in_project {
            return Err(
                "the credential file would be inside a project; set XDG_CONFIG_HOME \
                        to a directory outside it"
                    .into(),
            );
        }
        Ok(())
    }

    /// Every provider's entry, as stored; empty when there is no file. A file
    /// other users can read is refused.
    fn entries(&self) -> Result<Map<String, Value>, String> {
        let meta = match std::fs::metadata(&self.path) {
            Ok(meta) => meta,
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
            Err(why) => return Err(io_why("read", &why)),
        };
        if too_open(&meta) {
            return Err(format!(
                "the credential file is readable by others; run chmod 600 {}",
                self.path.display()
            ));
        }
        let text = std::fs::read_to_string(&self.path).map_err(|why| io_why("read", &why))?;
        let value: Value = serde_json::from_str(&text)
            .ok()
            .ok_or_else(|| "the credential file is not one this version can read".to_owned())?;
        let providers = value
            .get("providers")
            .and_then(Value::as_object)
            .filter(|_| value.get("version").and_then(Value::as_u64) == Some(VERSION));
        providers
            .cloned()
            .ok_or_else(|| "the credential file is not one this version can read".to_owned())
    }

    /// `provider`'s stored credential, or `None`.
    pub fn load(&self, provider: &str) -> Result<Option<Credential>, String> {
        match self.entries()?.get(provider) {
            Some(entry) => Credential::from_json(entry).map(Some),
            None => Ok(None),
        }
    }

    /// Replace `provider`'s entry, keeping the others, all or nothing.
    pub fn save(&self, provider: &str, credential: &Credential) -> Result<(), String> {
        let mut all = self.entries()?;
        all.insert(provider.to_owned(), credential.to_json());
        self.write(&all)
    }

    /// Remove `provider`'s entry, and the file when it was the last one;
    /// whether there was an entry.
    pub fn remove(&self, provider: &str) -> Result<bool, String> {
        let mut all = self.entries()?;
        let had = all.remove(provider).is_some();
        if all.is_empty() {
            return match std::fs::remove_file(&self.path) {
                Ok(()) => Ok(had),
                Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(false),
                Err(why) => Err(io_why("remove", &why)),
            };
        }
        if had {
            self.write(&all)?;
        }
        Ok(had)
    }

    fn write(&self, all: &Map<String, Value>) -> Result<(), String> {
        let dir = (self.path.parent())
            .ok_or_else(|| "the credential path has no directory".to_owned())?;
        make_dir(dir).map_err(|why| io_why("write", &why))?;
        let temp = dir.join(format!(".auth.json.{}.tmp", std::process::id()));
        let text = json!({"version": VERSION, "providers": all}).to_string();
        let written = (|| -> std::io::Result<()> {
            let mut file = create_private(&temp)?;
            file.write_all(text.as_bytes())?;
            file.sync_all()?;
            std::fs::rename(&temp, &self.path)
        })();
        if written.is_err() {
            #[expect(
                clippy::let_underscore_must_use,
                reason = "a leftover temporary file does not change what is reported"
            )]
            let _ = std::fs::remove_file(&temp);
        }
        written.map_err(|why| io_why("write", &why))
    }
}

#[cfg(unix)]
fn too_open(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o077 != 0
}

#[cfg(not(unix))]
fn too_open(_: &std::fs::Metadata) -> bool {
    false
}

#[cfg(unix)]
fn make_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

#[cfg(not(unix))]
fn make_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)
}

#[cfg(unix)]
fn create_private(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn create_private(path: &Path) -> std::io::Result<std::fs::File> {
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}

//! The credential file: `$XDG_CONFIG_HOME/writfold/auth.json`, else
//! `~/.config/writfold/auth.json`, mode 0600 in a 0700 directory, an object
//! keyed by provider ID, written whole to a sibling file and renamed over the
//! old one. Beside the credentials it keeps this installation's identifier
//! and its registration, which outlive a sign-out. Never inside a project or under a `.git` directory.
use super::credential::{Client, Credential};
use serde_json::{Map, Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};

const VERSION: u64 = 1;

/// What the last check of a sign-in came to. It holds no secret.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Check {
    pub at: u64,
    /// How many models the provider listed; none when it did not answer.
    pub models: Option<u64>,
    /// The sign-in ran out and could not be renewed.
    pub ended: bool,
}

impl Check {
    pub fn ended(at: u64) -> Self {
        Check {
            at,
            models: None,
            ended: true,
        }
    }

    fn to_json(self) -> Value {
        json!({"at": self.at, "models": self.models, "ended": self.ended})
    }

    fn from_json(value: &Value) -> Option<Self> {
        Some(Check {
            at: value.get("at")?.as_u64()?,
            models: value.get("models").and_then(Value::as_u64),
            ended: value.get("ended").and_then(Value::as_bool) == Some(true),
        })
    }
}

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

    /// The whole file, as stored; empty when there is none. A file other
    /// users can read is refused.
    fn whole(&self) -> Result<Map<String, Value>, String> {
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
        let value: Value = serde_json::from_str(&text).map_err(|why| {
            format!("the credential file is not one this version can read: {why}")
        })?;
        match value {
            Value::Object(all)
                if all.get("version").and_then(Value::as_u64) == Some(VERSION)
                    && all.get("providers").is_some_and(Value::is_object) =>
            {
                Ok(all)
            }
            _ => Err("the credential file is not one this version can read".to_owned()),
        }
    }

    /// `name`d under `table`, or null.
    fn entry(&self, table: &str, name: &str) -> Result<Value, String> {
        Ok(self
            .whole()?
            .get(table)
            .and_then(|all| all.get(name))
            .cloned()
            .unwrap_or(Value::Null))
    }

    /// `provider`'s stored credential, or `None`.
    pub fn load(&self, provider: &str) -> Result<Option<Credential>, String> {
        match self.entry("providers", provider)? {
            Value::Null => Ok(None),
            entry => Credential::from_json(&entry).map(Some),
        }
    }

    /// What the last check of `provider`'s sign-in came to.
    pub fn check(&self, provider: &str) -> Result<Option<Check>, String> {
        Ok(Check::from_json(&self.entry("checks", provider)?))
    }

    /// Keep it, or take it away. The caller holds the lock.
    pub fn set_check_held(&self, provider: &str, check: Option<Check>) -> Result<(), String> {
        let mut all = self.whole()?;
        Self::set(&mut all, "checks", provider, check.map(Check::to_json));
        self.write(all)
    }

    pub fn set_check(&self, provider: &str, check: Option<Check>) -> Result<(), String> {
        self.locked(|| self.set_check_held(provider, check))
    }

    /// The file's path, with the home folder written `~`.
    pub fn shown(&self) -> String {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        match home.and_then(|home| self.path.strip_prefix(home).ok()) {
            Some(rest) => format!("~/{}", rest.display()),
            None => self.path.display().to_string(),
        }
    }

    /// This installation's registration with `provider`, kept over a sign-out.
    pub fn client(&self, provider: &str) -> Result<Option<Client>, String> {
        match self.entry("clients", provider)? {
            Value::Null => Ok(None),
            entry => Client::from_json(&entry).map(Some),
        }
    }

    /// This installation's identifier, made and kept the first time.
    pub fn host(&self) -> Result<String, String> {
        self.locked(|| {
            let mut all = self.whole()?;
            if let Some(host) = all.get("host").and_then(Value::as_str) {
                return Ok(host.to_owned());
            }
            let host = super::oauth::host_id()?;
            all.insert("host".into(), json!(host));
            self.write(all)?;
            Ok(host)
        })
    }

    /// Put `value` at `name` under `table`, or take it out.
    fn set(all: &mut Map<String, Value>, table: &str, name: &str, value: Option<Value>) -> bool {
        let Some(rows) = all
            .entry(table)
            .or_insert_with(|| json!({}))
            .as_object_mut()
        else {
            return false;
        };
        match value {
            Some(value) => rows.insert(name.to_owned(), value).is_some(),
            None => rows.remove(name).is_some(),
        }
    }

    /// Replace `provider`'s entry, keeping the others, all or nothing. The
    /// caller holds the lock ([`Store::locked`]).
    pub fn save_held(&self, provider: &str, credential: &Credential) -> Result<(), String> {
        let mut all = self.whole()?;
        Self::set(&mut all, "providers", provider, Some(credential.to_json()));
        if let Credential::Chatgpt { client, .. } = credential {
            Self::set(&mut all, "clients", provider, Some(client.to_json()));
        }
        self.write(all)
    }

    pub fn save(&self, provider: &str, credential: &Credential) -> Result<(), String> {
        self.locked(|| {
            // A new sign-in has not been checked; a renewed one keeps what
            // was known of it.
            self.set_check_held(provider, None)?;
            self.save_held(provider, credential)
        })
    }

    /// Keep a registration whose sign-in cannot be used yet.
    pub fn save_client(&self, provider: &str, client: &Client) -> Result<(), String> {
        self.locked(|| {
            let mut all = self.whole()?;
            Self::set(&mut all, "clients", provider, Some(client.to_json()));
            self.write(all)
        })
    }

    /// Forget this installation's registration with `provider`.
    pub fn forget(&self, provider: &str) -> Result<bool, String> {
        self.locked(|| {
            let mut all = self.whole()?;
            let had = Self::set(&mut all, "clients", provider, None);
            self.write(all)?;
            Ok(had)
        })
    }

    /// Remove `provider`'s credential; whether there was one. The caller
    /// holds the lock.
    pub fn remove_held(&self, provider: &str) -> Result<bool, String> {
        let mut all = self.whole()?;
        let had = Self::set(&mut all, "providers", provider, None);
        Self::set(&mut all, "checks", provider, None);
        self.write(all)?;
        Ok(had)
    }

    pub fn remove(&self, provider: &str) -> Result<bool, String> {
        self.locked(|| self.remove_held(provider))
    }

    /// Do `work` while no other session changes the file. A refresh token
    /// is good once, so two sessions must not both spend it.
    pub fn locked<T>(&self, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        let dir = (self.path.parent())
            .ok_or_else(|| "the credential path has no directory".to_owned())?;
        make_dir(dir).map_err(|why| io_why("write", &why))?;
        let lock = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(".auth.lock"))
            .map_err(|why| io_why("lock", &why))?;
        lock.lock().map_err(|why| io_why("lock", &why))?;
        // Closing the file lets the lock go, however `work` ended.
        work()
    }

    /// Write the whole file; one that holds nothing is removed.
    fn write(&self, mut all: Map<String, Value>) -> Result<(), String> {
        let dir = (self.path.parent())
            .ok_or_else(|| "the credential path has no directory".to_owned())?;
        for table in ["providers", "clients", "checks"] {
            let empty = all
                .get(table)
                .and_then(Value::as_object)
                .is_none_or(Map::is_empty);
            if empty {
                all.remove(table);
            }
        }
        all.remove("version");
        if all.is_empty() {
            return match std::fs::remove_file(&self.path) {
                Err(why) if why.kind() != std::io::ErrorKind::NotFound => {
                    Err(io_why("remove", &why))
                }
                _ => Ok(()),
            };
        }
        all.insert("version".into(), json!(VERSION));
        all.entry("providers").or_insert_with(|| json!({}));
        let temp = dir.join(format!(".auth.json.{}.tmp", std::process::id()));
        let text = Value::Object(all).to_string();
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

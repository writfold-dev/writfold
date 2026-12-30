//! A separate Git repository and HOME per case. Only the CLI surface
//! is used: no direct planner calls or hand-written asset JSON.
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

pub type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct Kb {
    root: PathBuf,
    repo: PathBuf,
}

impl Drop for Kb {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

impl Kb {
    pub fn new(case: &str) -> Result<Self> {
        let root =
            std::env::temp_dir().join(format!("writfold-fields-{}-{case}", std::process::id()));
        fs::create_dir(&root)?;
        let kb = Self {
            repo: root.join("kb"),
            root,
        };
        fs::create_dir(kb.root.join("home"))?;
        fs::create_dir(&kb.repo)?;
        kb.git(&["init", "-q", "-b", "main"])?;
        kb.run(&["init"], 0)?;
        kb.commit()?;
        Ok(kb)
    }

    fn command(&self, program: &str) -> Result<Command> {
        let mut cmd = crate::own_home::command(program);
        cmd.current_dir(&self.repo)
            .env_clear()
            .env("PATH", std::env::var("PATH")?)
            .env("HOME", self.root.join("home"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_AUTHOR_NAME", "Fixture")
            .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
            .env("GIT_COMMITTER_NAME", "Fixture")
            .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid");
        Ok(cmd)
    }

    fn git(&self, args: &[&str]) -> Result {
        let out = self.command("git")?.args(args).output()?;
        assert!(out.status.success(), "git {args:?}: {out:?}");
        Ok(())
    }

    fn commit(&self) -> Result {
        self.git(&["add", "-A"])?;
        self.git(&["commit", "--allow-empty", "-qm", "synthetic KB"])
    }

    pub fn switch_to_clean_clone(&mut self) -> Result {
        self.commit()?;
        self.git(&["clone", "-q", "--no-local", ".", "../clone"])?;
        self.repo = self.root.join("clone");
        Ok(())
    }

    pub fn run(&self, args: &[&str], exit: i32) -> Result<String> {
        let out = self
            .command(env!("CARGO_BIN_EXE_writfold"))?
            .env("WRITFOLD_KB", &self.repo)
            .env("WRITFOLD_SESSION", "fields")
            .arg("kb")
            .args(args)
            .output()?;
        assert_eq!(out.status.code(), Some(exit), "kb {args:?}: {out:?}");
        let mut text = String::from_utf8(out.stdout)?;
        if exit != 0 {
            text.push_str(&String::from_utf8(out.stderr)?);
        }
        Ok(text)
    }

    pub fn declare(&self, path: &str, text: &str) -> Result {
        if let Some((group, sub)) = path.split_once('/')
            && matches!(group, "kinds" | "relations" | "lifecycles")
            && sub.ends_with(".toml")
        {
            let without_ext = sub.trim_end_matches(".toml");
            let (ns, stem) = match without_ext.rsplit_once('/') {
                Some((ns, s)) => (ns, s),
                None => ("", without_ext),
            };
            let prefix = match group {
                "kinds" => "kind",
                "relations" => "rel",
                _ => "life",
            };
            let dest = if ns.is_empty() {
                format!("{prefix}-{stem}.vocab")
            } else {
                format!("{ns}/{prefix}-{stem}.vocab")
            };
            let tmp = self.root.join(format!("xlate-{prefix}-{stem}"));
            let _ = fs::remove_dir_all(&tmp);
            fs::create_dir_all(tmp.join("inventory/assets"))?;
            let tmp_file = tmp.join(".writfold/vocabulary").join(path);
            fs::create_dir_all(tmp_file.parent().ok_or("no parent")?)?;
            fs::write(&tmp_file, text)?;
            let out = self
                .command(env!("CARGO_BIN_EXE_writfold"))?
                .env("WRITFOLD_KB", &tmp)
                .args(["kb", "vocab", "fmt", "--stdout"])
                .output()?;
            let body = if out.status.success() {
                let rendered = String::from_utf8(out.stdout)?;
                if ns.is_empty() {
                    rendered
                } else {
                    rendered
                        .replace(&format!("kind {ns}/"), "kind ")
                        .replace(&format!("relation {ns}/"), "relation ")
                        .replace(&format!("lifecycle {ns}/"), "lifecycle ")
                }
            } else {
                format!("-- invalid fixture\nkind {stem} {{\n")
            };
            let _ = fs::remove_dir_all(&tmp);
            let file = self.repo.join(".writfold/vocabulary").join(dest);
            fs::create_dir_all(file.parent().ok_or("no declaration directory")?)?;
            fs::write(file, body)?;
            return Ok(());
        }
        let file = self.repo.join(".writfold/vocabulary").join(path);
        fs::create_dir_all(file.parent().ok_or("no declaration directory")?)?;
        fs::write(file, text)?;
        Ok(())
    }

    pub fn kind(&self, name: &str, body: &str) -> Result {
        let short = name.rsplit('/').next().ok_or("no kind name")?;
        let text = format!(
            "schema = \"writfold-asset-kind/1\"\nkind = \"{short}\"\ndescription = \"Synthetic\"\n{body}\n"
        );
        self.declare(&format!("kinds/{name}.toml"), &text)
    }

    pub fn read(&self, id: &str) -> Result<String> {
        Ok(fs::read_to_string(
            self.repo.join(format!("inventory/assets/{id}.json")),
        )?)
    }

    // Compare bytes, not Git status: replacing an already dirty record or
    // queue entry would leave status unchanged. Exclude the derived index.
    fn files(&self) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
        let mut files = BTreeMap::new();
        let mut dirs = vec![self.repo.clone()];
        let local = self.repo.join(".git/writfold/proposals");
        if local.try_exists()? {
            dirs.push(local);
        }
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir)? {
                let path = entry?.path();
                if path == self.repo.join(".git") {
                    continue;
                }
                if path.is_dir() {
                    dirs.push(path);
                } else {
                    files.insert(path.strip_prefix(&self.repo)?.to_owned(), fs::read(path)?);
                }
            }
        }
        Ok(files)
    }

    pub fn reject(&self, args: &[&str], exit: i32, reasons: &[&str]) -> Result {
        let before = self.files()?;
        let text = self.run(args, exit)?;
        assert_eq!(
            self.files()?,
            before,
            "kb {args:?} changed the KB or a queue"
        );
        for &reason in reasons {
            assert!(
                text.contains(reason),
                "kb {args:?}: expected {reason:?} in {text}"
            );
        }
        Ok(())
    }
}

pub fn asset<'a>(kind: &'a str, options: &[&'a str]) -> Vec<&'a str> {
    named_asset("sample", kind, options)
}

pub fn named_asset<'a>(id: &'a str, kind: &'a str, options: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["record", "asset", id, "--kind", kind, "--name", "Sample"];
    args.extend_from_slice(options);
    args
}

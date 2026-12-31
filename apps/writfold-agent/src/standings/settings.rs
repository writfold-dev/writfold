//! One load for all harness settings (#1677): reads the operator's own
//! `harness.toml` once and each unique project `.writfold/harness.toml`
//! once, refusing a stray `harness.toml` under the other operator-folder
//! path (naming both paths) so nothing is silently skipped.
use super::{ModeFiles, Reports, apply, defaults};
use crate::roots::{
    Declared, HARNESS_FILE, expand, file_text, operator_dir_here, other_operator_dir_here, parse,
    project_files,
};
use std::path::{Path, PathBuf};
use writfold_core::native::task::Sitting;
use writfold_harness::children::Listed;
use writfold_harness::event::{ModelChoice, TaskConfig};
use writfold_harness::standings::{ScopeKind, Standings, StatementTable};

/// All settings for a session, loaded once at startup (#1677).
#[derive(Clone, Debug)]
pub struct Settings {
    pub operator: Option<Declared>,
    pub projects: Vec<(PathBuf, Declared)>,
    pub standings: Standings,
    pub modes: ModeFiles,
    pub reports: Reports,
}

pub type ChildModelsListed = (Option<Vec<Listed>>, Vec<(PathBuf, Vec<Listed>)>, bool);

impl Settings {
    /// Load settings for this process's `$HOME` and `$XDG_CONFIG_HOME`.
    pub fn load_here(work_tree: &Path, kb: &Path) -> Result<Self, String> {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        Self::load(
            operator_dir_here().as_deref(),
            other_operator_dir_here().as_deref(),
            work_tree,
            kb,
            home.as_deref(),
        )
    }

    /// Load settings from explicit operator folder, optional other candidate
    /// folder (for the stray-file refusal), `work_tree`, `kb`, and `home`.
    pub fn load(
        operator_dir: Option<&Path>,
        other_dir: Option<&Path>,
        work_tree: &Path,
        kb: &Path,
        home: Option<&Path>,
    ) -> Result<Self, String> {
        Self::load_with_reader(operator_dir, other_dir, work_tree, kb, home, file_text)
    }

    /// Same as [`Self::load`], with an injectable file reader (used to verify
    /// each settings file is read at most once per start).
    pub fn load_with_reader(
        operator_dir: Option<&Path>,
        other_dir: Option<&Path>,
        work_tree: &Path,
        kb: &Path,
        home: Option<&Path>,
        mut read_file: impl FnMut(&Path) -> Result<Option<String>, String>,
    ) -> Result<Self, String> {
        let operator_file = operator_dir.map(|dir| dir.join(HARNESS_FILE));
        let operator = match &operator_file {
            Some(file) => match read_file(file)? {
                Some(text) => {
                    Some(parse(&text).map_err(|why| format!("{}: {why}", file.display()))?)
                }
                None => {
                    check_other_operator_file(file, other_dir, &mut read_file)?;
                    None
                }
            },
            None => None,
        };
        let proj_paths = project_files(work_tree, kb);
        let mut projects = Vec::new();
        for file in &proj_paths {
            if let Some(text) = read_file(file)? {
                let declared = parse(&text).map_err(|why| format!("{}: {why}", file.display()))?;
                projects.push((file.clone(), declared));
            }
        }
        let reports = load_reports(operator_dir, operator_file.as_deref(), operator.as_ref())?;
        let mut standings = defaults();
        if let (Some(file), Some(declared)) = (&operator_file, &operator) {
            apply(&mut standings, declared, (file, true), (work_tree, home))?;
        }
        for (file, declared) in &projects {
            apply(&mut standings, declared, (file, false), (work_tree, home))?;
        }
        let modes = super::modes::from_declared(
            operator_file.as_deref(),
            operator.as_ref(),
            &projects,
            home,
            work_tree,
        )?;
        Ok(Settings {
            operator,
            projects,
            standings,
            modes,
            reports,
        })
    }

    pub fn servers(&self) -> Vec<crate::mcp::Server> {
        self.operator
            .as_ref()
            .map(|d| d.mcp.clone())
            .unwrap_or_default()
    }

    pub fn loads_instructions(&self) -> bool {
        self.operator
            .as_ref()
            .and_then(|d| d.instructions)
            .is_none_or(|(load, _)| load)
    }

    /// Whether interactive starts remember work trees in the projects list (#952).
    pub fn remembers_projects(&self) -> bool {
        self.operator
            .as_ref()
            .and_then(|d| d.remember)
            .is_none_or(|(remember, _)| remember)
    }

    /// Operator `[update] mode` setting (#1381); defaults to `Mode::Auto`.
    pub fn update_mode(&self) -> writfold_core::native::update::Mode {
        self.operator
            .as_ref()
            .and_then(|d| d.update)
            .map_or(writfold_core::native::update::Mode::Auto, |(mode, _)| mode)
    }

    pub fn records(&self) -> bool {
        !self.any_off(|d| d.record.is_some_and(|(on, _)| !on))
    }

    pub fn asks(&self) -> bool {
        !self.any_off(|d| d.ask.is_some_and(|(on, _)| !on))
    }

    fn any_off(&self, off: fn(&Declared) -> bool) -> bool {
        self.operator.as_ref().is_some_and(off) || self.projects.iter().any(|(_, d)| off(d))
    }

    pub fn turn(&self) -> (Option<u64>, &'static str) {
        let own = self.operator.as_ref().and_then(|d| d.turn).map(|(c, _)| c);
        let mut said = match own {
            Some(count) => (Some(count), HARNESS_FILE),
            None => (None, "the default"),
        };
        for (_, declared) in &self.projects {
            if let Some((count, _)) = declared.turn
                && count < said.0.unwrap_or(writfold_harness::engine::ROOT_FUEL)
            {
                said = (Some(count), "the project's harness.toml");
            }
        }
        said
    }

    pub fn compact_at(&self) -> Option<crate::roots::At> {
        self.operator
            .as_ref()
            .and_then(|d| d.compact)
            .map(|(at, _)| at)
    }

    pub fn screen(&self) -> crate::roots::Screen {
        let set = self
            .operator
            .as_ref()
            .and_then(|d| d.screen)
            .map(|(s, _)| s)
            .unwrap_or_default();
        set.with(|name| std::env::var(name).ok())
    }

    pub fn model(&self, asked: Option<String>) -> (ModelChoice, Vec<String>) {
        use crate::providers::short;
        let set = self
            .operator
            .as_ref()
            .and_then(|d| d.model.clone())
            .map(|(s, _)| s)
            .unwrap_or_default();
        let (asked, named) = (asked.map(|id| short(&id)), set.id.map(|id| short(&id)));
        let id = (asked.or(named)).unwrap_or_else(|| crate::provider::DEFAULT_MODEL.to_owned());
        let ids = set.ids.iter().map(|id| short(id)).collect();
        (ModelChoice { id, effort: None }, ids)
    }

    pub fn declared_model(&self) -> (Option<String>, Option<String>) {
        let set = self
            .operator
            .as_ref()
            .and_then(|d| d.model.clone())
            .map(|(s, _)| s)
            .unwrap_or_default();
        (set.id.map(|id| crate::providers::short(&id)), set.effort)
    }

    pub fn tasks(&self, sitting: Sitting) -> TaskConfig {
        let op = self.operator.as_ref().and_then(|d| d.tasks);
        let proj: Vec<crate::roots::TasksDeclared> =
            self.projects.iter().filter_map(|(_, d)| d.tasks).collect();
        crate::roots::tasks_cfg::resolve(op, &proj, sitting)
    }

    pub fn roots(&self, tree: &Path, home: &Path) -> crate::roots::Roots {
        let proj_refs: Vec<&Declared> = self.projects.iter().map(|(_, d)| d).collect();
        crate::roots::Roots::from_declared(self.operator.as_ref(), &proj_refs, tree, home)
    }

    /// Extract child-model lists from `[hold]` (operator) and `[only]` (project)
    /// `model:<spec>` scopes for `work_tree`.
    pub fn child_models_listed(&self, work_tree: &Path, home: Option<&Path>) -> ChildModelsListed {
        let op = self
            .operator
            .as_ref()
            .and_then(|d| models_in(d, StatementTable::Hold, work_tree, home));
        let strict = self
            .operator
            .as_ref()
            .and_then(|d| d.strict)
            .is_some_and(|(on, _)| on);
        let proj = self
            .projects
            .iter()
            .filter_map(|(file, d)| {
                let list = models_in(d, StatementTable::Only, work_tree, home)?;
                Some((file.clone(), list))
            })
            .collect();
        (op, proj, strict)
    }
}

/// Extract `model:<spec>` scopes from `declared` for `table` applying to `work_tree`.
pub(crate) fn models_in(
    declared: &Declared,
    table: StatementTable,
    work_tree: &Path,
    home: Option<&Path>,
) -> Option<Vec<Listed>> {
    let mut found = Vec::new();
    let mut saw_any = false;
    for block in &declared.statements {
        if block.table != table {
            continue;
        }
        if let Some((in_path, _)) = &block.in_tree
            && !same_tree(in_path, work_tree, home)
        {
            continue;
        }
        for scope in &block.scopes {
            if scope.kind == ScopeKind::Model
                && let Some(target) = &scope.target
            {
                saw_any = true;
                let full = crate::providers::full(target);
                if !found.iter().any(|l: &Listed| l.id == full) {
                    found.push(Listed {
                        id: full,
                        efforts: None,
                        note: None,
                    });
                }
            }
        }
    }
    saw_any.then_some(found)
}

/// Whether `in_path` (from `in = "..."`) names the same tree as `work_tree`.
pub(crate) fn same_tree(in_path: &str, work_tree: &Path, home: Option<&Path>) -> bool {
    let resolved = match home {
        Some(h) => expand(in_path, h).ok(),
        None => Some(PathBuf::from(in_path)).filter(|p| p.is_absolute()),
    };
    let Some(path) = resolved else {
        return false;
    };
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    canon(&path) == canon(work_tree)
}

fn check_other_operator_file(
    expected: &Path,
    other_dir: Option<&Path>,
    read_file: &mut impl FnMut(&Path) -> Result<Option<String>, String>,
) -> Result<(), String> {
    let Some(other_dir) = other_dir else {
        return Ok(());
    };
    let other_file = other_dir.join(HARNESS_FILE);
    if read_file(&other_file)?.is_some() {
        return Err(format!(
            "harness.toml was found at {} but your operator folder is {} (from XDG_CONFIG_HOME): move or symlink it to {} so settings are not skipped silently",
            other_file.display(),
            expected.parent().unwrap_or(expected).display(),
            expected.display()
        ));
    }
    Ok(())
}

fn load_reports(
    operator_dir: Option<&Path>,
    operator_file: Option<&Path>,
    operator: Option<&Declared>,
) -> Result<Reports, String> {
    let mut reports = Reports::default();
    let (Some(folder), Some(file), Some((set, line))) = (
        operator_dir,
        operator_file,
        operator.and_then(|d| d.reports.as_ref()),
    ) else {
        return Ok(reports);
    };
    if let Some(name) = &set.deny {
        reports.deny = writfold_kb::report::deny_list(&folder.join(name))
            .map_err(|why| format!("{}: line {line}: {why}", file.display()))?;
    }
    if let Some(to) = &set.to {
        reports.to = to.clone();
    }
    Ok(reports)
}

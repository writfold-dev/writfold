//! The policy warnings `kb lint` gives (policy spec 2.3): a checklist that
//! restricts `not_applicable` while its gate still accepts a waiver, and a
//! delivery mode that lists `references.denied` or a mechanical gate while
//! taking a waiver of it. Each is then one waive from being moot. A
//! warning, not an error: a team may want exactly that.
use super::{File, Kind};
use crate::defs::{Sink, Slot, toml};
use writfold_sources::diag::{Report, Severity};

/// The warning for one file, if it applies.
fn waivable(f: &File) -> Option<Report> {
    let d = crate::gate::def_check::check(&f.text, &f.stem, f.origin, &f.dir, &f.shown).ok()?;
    let spec = d.checklist.as_ref()?;
    spec.lists.na.as_ref()?;
    if !d.policy().waived {
        return None;
    }
    let mut sink = Sink::new(&f.shown, &f.text);
    let doc = toml::read(&f.text, &mut Sink::new("", &f.text));
    let span = doc.get("not_applicable").and_then(|e| match &e.value {
        Slot::Value(v) => Some(v.span),
        Slot::Broken => None,
    });
    let why = format!(
        "checklist {} restricts not_applicable but accepts a waiver: gate waive {} sets the whole checklist aside",
        d.id, d.id
    );
    let w = sink.push(Severity::Warning, "policy.waivable", span, why);
    w.label = "restricted here".into();
    w.help = Some(
        "add accept = [\"attested\"] to refuse waivers, or keep it if a waiver is wanted".into(),
    );
    Some(sink.report())
}

/// The warning for a checklist whose `takes` leaves out `look` while it
/// lists items in `none_found` (#232): a none-found row cites looks, and
/// `takes` does not narrow it, so the two keys say different things.
fn none_found_untaken(f: &File) -> Option<Report> {
    let d = crate::gate::def_check::check(&f.text, &f.stem, f.origin, &f.dir, &f.shown).ok()?;
    let spec = d.checklist.as_ref()?;
    let list = spec.provenance.takes.as_ref()?;
    let none = spec.lists.none.as_ref().is_some_and(|l| !l.is_empty());
    if !none || list.contains(&writfold_core::bind::Issuer::Look) {
        return None;
    }
    let mut sink = Sink::new(&f.shown, &f.text);
    let doc = toml::read(&f.text, &mut Sink::new("", &f.text));
    let span = doc.get("takes").and_then(|e| match &e.value {
        Slot::Value(v) => Some(v.span),
        Slot::Broken => None,
    });
    let why = format!(
        "checklist {} takes {} but lists items in none_found, whose rows cite looks: takes does not narrow a none-found row",
        d.id,
        crate::gate::checklist::takes::phrase(list)
    );
    let w = sink.push(Severity::Warning, "policy.none-found-untaken", span, why);
    w.label = "no look here".into();
    w.help = Some("add \"look\" to takes, or take the items out of none_found".into());
    Some(sink.report())
}

/// Shell builtins that are not also programs: as `argv[0]` of a command
/// executed directly they never run (#238).
const BUILTINS: [&str; 16] = [
    "cd", "source", ".", "export", "alias", "eval", "exec", "set", "unset", "shopt", "declare",
    "local", "let", "ulimit", "umask", "wait",
];

/// Whether `name` is an executable file in a directory of `path`.
fn on_path(name: &str, path: &std::ffi::OsStr) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::env::split_paths(path).any(|dir| {
        std::fs::metadata(dir.join(name))
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    })
}

/// The warning for a gate whose `argv[0]` is a shell builtin, or names
/// no path and is not on `PATH` here (#238): the check would not start, so
/// its receipt reads `unknown`. `kb lint` runs no command.
fn argv_program(f: &File) -> Option<Report> {
    let d = crate::gate::def_check::check(&f.text, &f.stem, f.origin, &f.dir, &f.shown).ok()?;
    let program = d.argv.first()?;
    let (code, why, help) = if BUILTINS.contains(&program.as_str()) {
        (
            "policy.argv-builtin",
            format!(
                "gate {}'s argv[0] `{program}` is a shell builtin: executed directly, never by a shell, it never runs",
                d.id
            ),
            "write it as argv = [\"sh\", \"-c\", \"…\"]",
        )
    } else if program.contains('/') || program.contains('{') {
        return None;
    } else {
        let path = std::env::var_os("PATH").unwrap_or_default();
        if on_path(program, &path) {
            return None;
        }
        (
            "policy.argv-not-found",
            format!(
                "gate {}'s argv[0] `{program}` is not on PATH here: the check would not start, and its receipt would read unknown",
                d.id
            ),
            "install it, name it by path, or list the wrapper's status in unknown_exit",
        )
    };
    let mut sink = Sink::new(&f.shown, &f.text);
    let doc = toml::read(&f.text, &mut Sink::new("", &f.text));
    let span = doc.get("argv").and_then(|e| match &e.value {
        Slot::Value(v) => Some(v.span),
        Slot::Broken => None,
    });
    let w = sink.push(Severity::Warning, code, span, why);
    w.label = "argv[0] here".into();
    w.help = Some(help.into());
    Some(sink.report())
}

/// The warning for a delivery mode that lists `references.denied` or a
/// mechanical gate and still takes a waiver of it (no `waivable`, or one
/// that names it): the deny list is then one `deliver waive` from moot.
fn mode_waivable(f: &File) -> Option<Report> {
    if f.stem == "guard" || f.stem.starts_with("deny-") {
        return None;
    }
    let root = f.dir.parent().and_then(std::path::Path::parent)?;
    let mode = crate::deliver::mode::mode(root, &f.stem).ok()?;
    let deny = crate::deliver::config::Deny {
        audience: "internal".into(),
        path: None,
        rules: Vec::new(),
    };
    let ob = crate::deliver::config::obligations(&mode, &deny)
        .into_iter()
        .find(|o| {
            o.accept().waived
                && (o.name == crate::deliver::config::REFERENCES
                    || o.gate.as_ref().is_some_and(|g| g.class == "mechanical"))
        })?;
    let mut sink = Sink::new(&f.shown, &f.text);
    let doc = toml::read(&f.text, &mut Sink::new("", &f.text));
    let key = match ob.gate {
        Some(_) => "gates",
        None => "checks",
    };
    let span = doc.get(key).and_then(|e| match &e.value {
        Slot::Value(v) => Some(v.span),
        Slot::Broken => None,
    });
    let why = format!(
        "mode {} lists {} and takes a waiver of it: deliver waive sets it aside",
        mode.name, ob.name
    );
    let w = sink.push(Severity::Warning, "policy.waivable", span, why);
    w.label = "listed here".into();
    w.help = Some(match ob.gate {
        Some(g) => format!("add accept = [\"satisfied\"] to .writfold/gates/{}.toml to refuse waivers, or keep it if a waiver is wanted", g.id),
        None => "add waivable = [] (or the names a waiver may set aside) to refuse it, or keep it if a waiver is wanted".into(),
    });
    Some(sink.report())
}

/// The warning for a template whose loop step (`loop=`, #78) can be ended
/// by whoever walks it with a statement: every gate of the step is
/// `attested` or `checklist` class, or accepts a waiver.
fn self_exit(f: &File, all: &[File]) -> Option<Report> {
    let (_, _, steps) =
        crate::plan::template_check::check(&f.text, Some(&f.stem), &f.shown).ok()?;
    let gate = |id: &str| {
        let g = all.iter().find(|g| g.kind == Kind::Gate && g.stem == id)?;
        crate::gate::def_check::check(&g.text, &g.stem, g.origin, &g.dir, &g.shown).ok()
    };
    let step = steps.iter().find(|s| {
        s.repeat.is_some()
            && !s.gates.is_empty()
            && s.gates.iter().all(|id| {
                gate(id).is_some_and(|d| {
                    matches!(d.class.as_str(), "attested" | "checklist") || d.policy().waived
                })
            })
    })?;
    let mut sink = Sink::new(&f.shown, &f.text);
    let doc = toml::read(&f.text, &mut Sink::new("", &f.text));
    let span = doc.get("steps").and_then(|e| match &e.value {
        Slot::Value(v) => Some(v.span),
        Slot::Broken => None,
    });
    let why = format!(
        "loop step {} ends on gates its walker can meet with a statement ({}): the loop is one attest or waive from done",
        step.id,
        step.gates.join(", ")
    );
    let w = sink.push(Severity::Warning, "policy.self-exit", span, why);
    w.label = "loop here".into();
    w.help = Some("add a mechanical gate to the step, or accept = [\"satisfied\"] on its gates, or keep it if a statement is the exit you want".into());
    Some(sink.report())
}

/// A rule that requires `never` with `deny` and nothing narrowing it (#247):
/// every matched call is refused, for everyone, everywhere.
fn always_deny(f: &File) -> Option<Report> {
    let rule = crate::guard::rules::parse(&f.text, &f.stem, &f.shown).ok()?;
    let never = rule.require.contains(&crate::guard::rules::Require::Never);
    let narrowed = !rule.agents.is_empty() || !rule.repos.is_empty() || !rule.paths.is_empty();
    if !never || rule.action != writfold_core::guard::Action::Deny || narrowed {
        return None;
    }
    let mut sink = Sink::new(&f.shown, &f.text);
    let why = format!(
        "rule {} requires never with action = \"deny\" and no agents, repos or paths: it denies every matched call",
        rule.id
    );
    let w = sink.push(Severity::Warning, "policy.always-deny", None, why);
    w.help = Some(
        "narrow it with agents, repos or paths, or use action = \"ask\" for an approval".into(),
    );
    Some(sink.report())
}

/// A rule that requires `saw:file.read.whole:` while a harness binding in
/// force reports no extent (#371): there the requirement is `unknown`, so
/// the rule takes its action on every call it matches. A warning, not an
/// error: a rule file with an error does not load.
fn unmeetable_here(f: &File, all: &[File]) -> Option<Report> {
    let rule = crate::guard::rules::parse(&f.text, &f.stem, &f.shown).ok()?;
    let whole = rule.require.iter().any(|q| {
        matches!(
            q,
            crate::guard::rules::Require::Saw(_, _, crate::guard::rules::SawQual::Whole)
        )
    });
    let silent: Vec<String> = all
        .iter()
        .filter(|b| b.kind == Kind::Harness)
        .filter_map(|b| crate::guard::binding::check(&b.text, &b.stem, &b.shown).ok())
        .filter(|b| !b.reports_extent())
        .map(|b| b.id)
        .collect();
    if !whole || silent.is_empty() {
        return None;
    }
    let mut sink = Sink::new(&f.shown, &f.text);
    let w = sink.push(
        Severity::Warning,
        "policy.unmeetable-here",
        None,
        crate::guard::binding::unmeetable(&rule.id, &silent),
    );
    w.help = Some(crate::guard::binding::UNMEETABLE_HELP.into());
    Some(sink.report())
}

/// A rule that requires `saw:skill:<id>` while no file declares the skill
/// (RFC 2026-12-19-skill-load-witness): it is witnessed by name only, and an
/// actor without the host's skill tool cannot meet it.
fn skill_undeclared(f: &File, all: &[File]) -> Option<Report> {
    let rule = crate::guard::rules::parse(&f.text, &f.stem, &f.shown).ok()?;
    let mut sink = Sink::new(&f.shown, &f.text);
    for q in &rule.require {
        let crate::guard::rules::Require::Saw(
            crate::guard::event::Kind::Skill,
            id,
            crate::guard::rules::SawQual::Plain,
        ) = q
        else {
            continue;
        };
        if all.iter().any(|d| d.kind == Kind::Skill && &d.stem == id) {
            continue;
        }
        let why = format!(
            "rule {} requires saw:skill:{id} and no file declares the skill: it is witnessed by name only, and an actor without the host's skill tool cannot meet it",
            rule.id
        );
        let w = sink.push(Severity::Warning, "rule.skill-undeclared", None, why);
        w.help = Some(format!(
            "declare it in .writfold/skills/{id}.toml with an instructions_file, so a whole read of that file meets it"
        ));
    }
    let report = sink.report();
    (!report.diagnostics.is_empty()).then_some(report)
}

/// A stop rule that judges a child's stop (`agents` names more than `main`)
/// and requires something about the turn as a whole (RFC
/// 2026-12-19-child-start-and-stop): a child may not be able to meet it.
fn child_stop_run(f: &File) -> Option<Report> {
    use crate::guard::rules::{Event, Require};
    let rule = crate::guard::rules::parse(&f.text, &f.stem, &f.shown).ok()?;
    let child = rule.agents.iter().any(|a| a != "main");
    let whole = rule.require.iter().find(|q| {
        matches!(
            q,
            Require::GatesMet | Require::StepMet | Require::StepSettled | Require::PlanFresh
        )
    })?;
    if rule.event != Event::Stop || !child {
        return None;
    }
    let mut sink = Sink::new(&f.shown, &f.text);
    let why = format!(
        "stop rule {} judges a child's stop and requires {}, which is about the turn as a whole: a child may not be able to meet it",
        rule.id,
        whole.name()
    );
    let w = sink.push(Severity::Warning, "rule.child-stop-run", None, why);
    w.help = Some(
        "require what the child itself does (saw:...), or leave the whole-turn requirement to the main agent with agents = [\"main\"]".into(),
    );
    Some(sink.report())
}

/// A skill whose host file (`.claude/skills/<id>/SKILL.md`) holds other
/// bytes than the declared instructions: one skill has one text.
fn two_texts(f: &File) -> Option<Report> {
    let top = crate::agents::inspect::top_of(&f.dir);
    let def = crate::agents::manifest::check(
        crate::agents::DefKind::Skill,
        &f.text,
        &f.stem,
        &f.shown,
        &top,
    )
    .ok()?;
    let declared = crate::agents::inspect::instruction_bytes(&def).ok()?;
    let host = crate::guard::skill_decl::host_file(&top, &f.stem);
    let held = crate::files::bytes(&host).ok()?;
    if held == declared {
        return None;
    }
    let mut sink = Sink::new(&f.shown, &f.text);
    let why = format!(
        "the skill {} has a host file {} whose bytes differ from the declared instructions: one skill has one text",
        f.stem,
        host.strip_prefix(&top).unwrap_or(&host).display()
    );
    let e = sink.push(Severity::Error, "skill.two-texts", None, why);
    e.help = Some("make the host file the declared text, or delete it".into());
    Some(sink.report())
}

/// A gate scope pattern that names the KB's `runs/` folder by itself
/// (`runs/**`, `kb/runs/*.json`) is an error (#1773): a receipt cannot be
/// among the bytes it judges. Wide patterns (`**`) stay allowed and read
/// without `runs/`.
fn scope_runs(f: &File) -> Option<Report> {
    let d = crate::gate::def_check::check(&f.text, &f.stem, f.origin, &f.dir, &f.shown).ok()?;
    let top = f.dir.parent().and_then(std::path::Path::parent)?;
    let prefix = match f.origin {
        crate::defs::Origin::Kb => crate::workspace::find_repo(top)
            .ok()
            .flatten()
            .and_then(|repo| {
                let rel = top.strip_prefix(&repo.work_tree).ok()?;
                let s = rel.to_string_lossy();
                Some(if s.is_empty() {
                    "runs/".to_owned()
                } else {
                    format!("{s}/runs/")
                })
            })
            .unwrap_or_else(|| "runs/".to_owned()),
        crate::defs::Origin::Repo => {
            if !crate::workspace::is_root(top) {
                return None;
            }
            "runs/".to_owned()
        }
    };
    let bad: Vec<&str> = d
        .scope
        .iter()
        .map(String::as_str)
        .filter(|pat| writfold_core::scope::names_runs_only(pat, &prefix))
        .collect();
    if bad.is_empty() {
        return None;
    }
    let mut sink = Sink::new(&f.shown, &f.text);
    let doc = toml::read(&f.text, &mut Sink::new("", &f.text));
    let items = match doc.get("scope").map(|e| &e.value) {
        Some(Slot::Value(v)) => match &v.value {
            crate::defs::Value::List(items) => Some(items.as_slice()),
            _ => None,
        },
        _ => None,
    };
    for pat in bad {
        let span = items
            .and_then(|list| list.iter().find(|item| item.str() == pat))
            .map(|item| item.span);
        let why = format!(
            "gate {}'s scope `{pat}` names the KB's run records ({prefix}): a receipt cannot be among the bytes it judges",
            d.id
        );
        let e = sink.push(Severity::Error, "policy.scope-runs", span, why);
        e.label = "names run records".into();
        e.help = Some(
            "remove this pattern; a gate's scope covers subject files, never the KB's runs/ folder"
                .into(),
        );
    }
    Some(sink.report())
}

/// Every policy warning of the definition files.
pub fn check(all: &[File]) -> Report {
    let mut report = Report::default();
    for f in all.iter() {
        let found = match f.kind {
            Kind::Gate => {
                for found in [none_found_untaken(f), argv_program(f), scope_runs(f)]
                    .into_iter()
                    .flatten()
                {
                    report.extend(found);
                }
                waivable(f)
            }
            Kind::Mode => mode_waivable(f),
            Kind::Template => self_exit(f, all),
            Kind::Guard => {
                for found in [
                    unmeetable_here(f, all),
                    skill_undeclared(f, all),
                    child_stop_run(f),
                    super::flow::restated(f),
                ]
                .into_iter()
                .flatten()
                {
                    report.extend(found);
                }
                always_deny(f)
            }
            Kind::Skill => two_texts(f),
            _ => None,
        };
        if let Some(found) = found {
            report.extend(found);
        }
    }
    report
}

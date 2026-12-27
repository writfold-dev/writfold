#!/usr/bin/env python3
"""The bounded checks of the repository: what is declared, what is recorded,
and the check of the two that starts no tool (#1390).

Three kinds: TLC over the models under `spec/`, Kani over the declared
harnesses, loom over the declared tests. `bounded.toml` declares every
run and what it must say; `bounded.json` records, for each run,
the digest of what it depends on, what it said, what was explored and
how long it took.

`scripts/bounded check` fails when a file is declared nowhere, a declared
file is missing, a run has no record of its current inputs, or a document
cites a model that is not declared. The quality gate runs it, so a model
that changed without its run is refused where it is merged. Running the
tools is `bounded_run.py`; nothing here starts a process.

These are checks up to a bound. A run that passed says that nothing was
found within the bounds of its configuration, and no more.
"""
from __future__ import annotations

import datetime
import hashlib
import json
from pathlib import Path
import re
import tomllib

ROOT = Path(__file__).resolve().parent.parent
DECLARED = "bounded.toml"
# Not under proofs/: every claim there has the folder as its input, so a record
# of another tool would make all of them stale.
RECORD = "bounded.json"
NO_ERROR = "no error"
TEMPORAL = "violates a temporal property"
TOOLS = ("tlc", "kani", "loom")
# Where a document or a source may name a model.
CITING = ("docs", "README.md", "AGENTS.md", "apps", "crates", "tools", "laws", "scripts")
CITED = re.compile(r"\b([A-Z][A-Za-z0-9]*)((?:\.[A-Za-z0-9-]+)*)\.(tla|cfg)\b")
SECTIONS = ("INVARIANT", "INVARIANTS", "PROPERTY", "PROPERTIES")
KEYWORDS = SECTIONS + (
    "SPECIFICATION", "CONSTANT", "CONSTANTS", "CONSTRAINT", "CONSTRAINTS", "ACTION_CONSTRAINT",
    "ACTION_CONSTRAINTS", "INIT", "NEXT", "SYMMETRY", "VIEW", "CHECK_DEADLOCK", "ALIAS",
    "POSTCONDITION", "TYPE", "TYPE_CONSTRAINT",
)
MARKS = {"kani": "kani::proof", "loom": "cfg(loom)"}
BUILT_IN = {"std", "core", "alloc", "kani", "crate", "super", "self"}


class Refused(Exception):
    """Something the declaration, the record or the tree says that cannot stand."""


class Run:
    """One declared run: a tool, a name, what it must say, what it depends on."""

    def __init__(self, tool: str, name: str, expect: str, inputs: list[str], slow: bool, **more):
        self.tool, self.name, self.expect, self.slow = tool, name, expect, slow
        self.inputs = sorted(set(inputs))
        self.more = more

    @property
    def key(self) -> str:
        return f"{self.tool} {self.name}"

    def digest(self, root: Path, tools: dict[str, str]) -> str:
        """Of the tool's identity, what the run must say, each input's bytes and the locked crates it uses."""
        h = hashlib.sha256()
        parts = [tools[self.tool], self.expect, str(self.more.get("bound", ""))]
        parts += locked(root, self.more.get("crates", []))
        for part in parts:
            h.update(part.encode() + b"\0")
        for path in self.inputs:
            h.update(path.encode() + b"\0")
            h.update(hashlib.sha256((root / path).read_bytes()).digest())
        return "sha256:" + h.hexdigest()


def pins(root: Path) -> dict[str, dict]:
    lock = json.loads((root / "toolchains.lock.json").read_text())
    found = {a["name"]: a for a in lock["artifacts"] if a["name"] in TOOLS}
    missing = [tool for tool in TOOLS if tool not in found]
    if missing:
        raise Refused(f"toolchains.lock.json pins no {', '.join(missing)}")
    return found


def tool_identities(root: Path) -> dict[str, str]:
    """The pinned tools, as `toolchains.lock.json` names them."""
    return {name: f"{name} {a['version']} sha256:{a['archive_sha256']}" for name, a in pins(root).items()}


def locked(root: Path, crates: list[str]) -> list[str]:
    """The entries of Cargo.lock for these crates and everything they depend on."""
    if not crates:
        return []
    packages: dict[str, list[dict]] = {}
    for package in tomllib.loads((root / "Cargo.lock").read_text())["package"]:
        packages.setdefault(package["name"], []).append(package)
    seen: dict[str, str] = {}
    todo = list(crates)
    while todo:
        name = todo.pop().split(" ")[0]
        if name in seen:
            continue
        if name not in packages:
            raise Refused(f"{DECLARED}: Cargo.lock has no crate {name}")
        entries = sorted(packages[name], key=lambda p: p["version"])
        seen[name] = " ".join(f"{p['version']} {p.get('checksum', p.get('source', 'workspace'))}" for p in entries)
        for package in entries:
            todo += package.get("dependencies", [])
    return [f"{name} {seen[name]}" for name in sorted(seen)]


def named(text: str, sections: tuple[str, ...] = SECTIONS) -> list[str]:
    """The names a TLC configuration lists under these sections."""
    names, inside = [], False
    for line in text.splitlines():
        words = line.split("\\*")[0].split()
        if not words:
            continue
        if words[0] in KEYWORDS:
            inside = words[0] in sections
            words = words[1:]
        if inside:
            names += words
    return names


def declared(root: Path) -> list[Run]:
    """Every run `bounded.toml` declares, refused when it is not well formed."""
    data = tomllib.loads((root / DECLARED).read_text())
    if data.get("version") != 1:
        raise Refused(f"{DECLARED}: version 1 is the only one this script reads")
    runs: list[Run] = []
    for model in data.get("model", []):
        name = model["name"]
        unknown = set(model) - {"name", "pass", "violates", "slow", "never_ended", "code", "tests", "no_code",
                                "idle", "unreached", "premise"}
        if unknown:
            raise Refused(f"{DECLARED}: model {name} has the unknown key {sorted(unknown)[0]}")
        slow = set(model.get("slow", []))
        expects = {config: NO_ERROR for config in model.get("pass", [])}
        for config, violated in model.get("violates", {}).items():
            if config in expects:
                raise Refused(f"{DECLARED}: {config} is declared to pass and to violate {violated}")
            expects[config] = f"violates {violated}"
        if not model.get("pass"):
            raise Refused(f"{DECLARED}: model {name} declares no configuration that passes")
        for config in sorted(slow - set(expects)):
            raise Refused(f"{DECLARED}: {config} is in the slow set of {name} and is no run of it")
        for config, why in model.get("never_ended", {}).items():
            if config in expects:
                raise Refused(f"{DECLARED}: {config} is declared as a run and as one that never ended")
            if not config.startswith(name + ".") or not config.endswith(".cfg") or not str(why).strip():
                raise Refused(f"{DECLARED}: never_ended of {name} takes a configuration of it and what is known of it")
        for config, expect in expects.items():
            if not config.startswith(name + ".") or not config.endswith(".cfg"):
                raise Refused(f"{DECLARED}: {config} is not a configuration of {name}")
            runs.append(Run("tlc", config, expect, [f"spec/{name}.tla", f"spec/{config}"], config in slow, model=name))
    for check in data.get("kani", []):
        slow = set(check.get("slow", []))
        for harness in check["harnesses"]:
            runs.append(Run("kani", f"{check['package']} {harness}", NO_ERROR, check["sources"], harness in slow,
                            package=check["package"], harness=harness, bound=check["bound"],
                            crates=check.get("crates", [])))
    for check in data.get("loom", []):
        runs.append(Run("loom", f"{check['package']} {check['test']}", NO_ERROR, check["sources"],
                        bool(check.get("slow")), package=check["package"], test=check["test"],
                        target=check.get("target", "bin"), scenarios=check["scenarios"], bound=check["bound"],
                        crates=check.get("crates", [])))
    keys = [run.key for run in runs]
    for key in sorted(set(keys)):
        if keys.count(key) > 1:
            raise Refused(f"{DECLARED}: {key} is declared twice")
    return runs


def settings(root: Path) -> dict:
    data = tomllib.loads((root / DECLARED).read_text())
    never = {config: why for model in data.get("model", []) for config, why in model.get("never_ended", {}).items()}
    return {"limits": data.get("limits", {}), "spec": data.get("spec", {}), "cited": data.get("cited", {}),
            "never_ended": never}


def seal(key: str, entry: dict) -> str:
    """Of an entry as this script wrote it. It tells a line edited by hand from
    one a run wrote; it is no secret, and whoever computes it can write any line."""
    body = {name: value for name, value in entry.items() if name != "seal"}
    return hashlib.sha256(json.dumps([key, body], sort_keys=True).encode()).hexdigest()[:16]


def read_record(root: Path) -> dict:
    path = root / RECORD
    if not path.exists():
        return {"version": 1, "runs": {}}
    record = json.loads(path.read_text())
    if record.get("version") != 1:
        raise Refused(f"{RECORD}: version 1 is the only one this script reads")
    return record


def write_record(root: Path, record: dict) -> None:
    """One run a line, in the order of their names, so that two changes meet only on the runs both made;
    then the looks (bounded_tie.py), one a line, by model and function, each function's in the order they were made."""
    lines = ['{', ' "version": 1,',
             ' "about": "Bounded checks: what each run said within the bounds of its configuration. scripts/bounded writes it.",',
             ' "runs": {']
    runs = sorted(record["runs"].items())
    for at, (key, entry) in enumerate(runs):
        comma = "," if at + 1 < len(runs) else ""
        lines.append(f"  {json.dumps(key)}: {json.dumps(entry, sort_keys=True)}{comma}")
    looks = sorted(record.get("looks", []), key=lambda look: (look["model"], look["function"]))
    if looks:
        lines += [' },', ' "looks": [']
        lines += [f"  {json.dumps(look, sort_keys=True)}{',' if at + 1 < len(looks) else ''}" for at, look in enumerate(looks)]
        lines += [' ]', '}']
    else:
        lines += [' }', '}']
    (root / RECORD).parent.mkdir(parents=True, exist_ok=True)
    (root / RECORD).write_text("\n".join(lines) + "\n")


def spec_faults(root: Path, runs: list[Run], extra: dict) -> list[str]:
    """What lies in `spec/` and is declared nowhere, what is declared and not
    there, and a configuration whose run would say nothing."""
    faults = []
    models = {run.more["model"] for run in runs if run.tool == "tlc"}
    configs = {run.name for run in runs if run.tool == "tlc"}
    other = set(extra["spec"].get("other", []))
    for path in sorted((root / "spec").iterdir()):
        name = path.name
        model = name.split(".")[0]
        if name.endswith(".tla") and model not in models:
            faults.append(f'spec/{name} is a model that {DECLARED} does not declare. Add:\n'
                          f'  [[model]]\n  name = "{model}"\n  pass = ["{model}.cfg"]\n'
                          f'  [model.violates]\n  "{model}.mutant-X.cfg" = "TheInvariantItMustViolate"\n'
                          f'then `scripts/bounded run --only {model}.` and commit {RECORD}')
        elif name.endswith(".cfg") and name not in configs and name not in extra.get("never_ended", {}):
            where = f'the [[model]] named "{model}"' if model in models else f'a new [[model]] named "{model}"'
            faults.append(f'spec/{name} is a configuration that {DECLARED} does not declare. Add it to {where}: '
                          f'to `pass` if it must end with no error, or to [model.violates] as '
                          f'"{name}" = "TheInvariantItMustViolate"; then `scripts/bounded run --only {name}`')
        elif not name.endswith((".tla", ".cfg")) and name not in other:
            faults.append(f"spec/{name} is neither a model nor a configuration, and [spec] other does not list it")
    for name in sorted(other):
        if not (root / "spec" / name).exists():
            faults.append(f"[spec] other lists {name}, which is not there")
    for name in sorted(extra.get("never_ended", {})):
        if not (root / "spec" / name).exists():
            faults.append(f"never_ended lists {name}, which is not there")
    for run in runs:
        for path in run.inputs:
            if not (root / path).is_file():
                faults.append(f"{run.key}: {path} is not there")
        if run.tool != "tlc" or not (root / "spec" / run.name).is_file():
            continue
        text = (root / "spec" / run.name).read_text()
        names = named(text)
        if not names:
            faults.append(f"{run.key}: the configuration names no invariant and no property, so a pass would say nothing")
        if run.expect not in (NO_ERROR, TEMPORAL):
            violated = run.expect.split(" ", 1)[1]
            if violated not in names:
                faults.append(f"{run.key}: must violate {violated}, which the configuration does not name")
        if run.expect == TEMPORAL and len(named(text, SECTIONS[2:])) < 2:
            faults.append(f"{run.key}: `a temporal property` is for a configuration that lists several; name the one")
    return faults


def bare(text: str) -> str:
    """Rust without its comments, strings and character literals."""
    text = re.sub(r"//[^\n]*", "", text)
    text = re.sub(r'"(?:\\.|[^"\\])*"', '""', text)
    return re.sub(r"'(?:\\.|[^'\\])'", "' '", text)


def crate_of(root: Path, path: Path) -> Path:
    for folder in path.parents:
        if (folder / "Cargo.toml").is_file():
            return folder
        if folder == root:
            break
    raise Refused(f"{path.relative_to(root)} is in no crate")


def module_file(source: Path, segments: list[str]) -> Path | None:
    """The file of the longest module path under `source` that these segments name."""
    for length in range(len(segments), 0, -1):
        base = source.joinpath(*segments[:length])
        for file in (base.with_suffix(".rs"), base / "mod.rs"):
            if file.is_file():
                return file
    return None


PATH = re.compile(r"\bmod\s+[a-z_0-9]+\s*\{|[{}]"
                  r"|(?<![\w:.])((?:super::)+|crate::|[a-z][a-z0-9_]*::)((?:[a-z_][a-z0-9_]*::)*)(\{)?")


def reaches(path: Path, source: Path, members: dict[str, Path], external: set[str]) -> tuple[set[Path], set[str], list[str]]:
    """The files of its crate and of the workspace that a source names, the
    crates of the lock file it names, and what could not be followed."""
    text = bare(path.read_text())
    files: set[Path] = set()
    crates: set[str] = set()
    unread: list[str] = []
    root_file = next((f for f in (source / "lib.rs", source / "main.rs") if f.is_file()), path)
    own = path.parent if path.name in ("mod.rs", "lib.rs", "main.rs") else path.with_suffix("")
    above = path.parent.parent if path.name == "mod.rs" else path.parent
    for found in re.finditer(r"(#\[cfg\(test\)\]\s*)?^[ \t]*(?:pub(?:\([a-z]+\))?\s+)?mod\s+([a-z_0-9]+)\s*;", text, re.M):
        child = module_file(own, [found.group(2)])
        if child and not found.group(1):
            files.add(child)
    inline: list[bool] = []  # one for each open brace: is it an inline module's
    for found in PATH.finditer(text):
        word = found.group(0)
        if word == "}":
            if inline:
                inline.pop()
            continue
        if found.group(1) is None:
            inline.append(word != "{")
            continue
        head, segments = found.group(1), [s for s in found.group(2).split("::") if s]
        if found.group(3):
            inline.append(False)
        else:
            last = re.match(r"[a-z_][a-z0-9_]*", text[found.end():])
            if last:
                segments.append(last.group(0))
        if head == "crate::":
            if found.group(3) and not segments:
                unread.append("crate::{…}")
            files.add(module_file(source, segments) or root_file)
        elif head.startswith("super::"):
            up = head.count("super::") - sum(inline[:-1] if found.group(3) else inline)
            if up == 1 and path != root_file:
                parent = next((f for f in (above.with_suffix(".rs"), above / "mod.rs") if f.is_file()), root_file)
                files.add(parent)
            elif up > 1:
                unread.append(head)
        else:
            name = head[:-2]
            if name in members and members[name] != source:
                files.add(module_file(members[name], segments) or members[name] / "lib.rs")
            elif name in external and name not in BUILT_IN:
                crates.add(name)
    files.discard(path)
    return files, crates, unread


def harnesses_of(text: str) -> tuple[set[str], bool]:
    """The Kani harnesses a source declares, by name, and whether all could be read."""
    text = bare(text)
    names = set(re.findall(r"#\[kani::proof\](?:\s*#\[[^\]]*\])*\s*(?:pub\s+)?fn\s+([a-z_0-9]+)", text))
    sites, read = text.count("#[kani::proof]"), len(names)
    for macro in re.split(r"(?=macro_rules!\s*[a-z_0-9]+)", text)[1:]:
        name = macro.split("!")[1].split()[0]
        end = re.search(r"\n\s*\}\s*\n", macro)
        body = macro[: end.end()] if end else macro
        if "#[kani::proof]" in body:
            read += body.count("#[kani::proof]")
            names |= set(re.findall(rf"\b{name}!\s*\(\s*([a-z_0-9]+)", text))
    return names, read >= sites


def site_faults(root: Path, listed: dict[str, set[str]]) -> list[str]:
    """A file with a Kani or loom site that is a source of no declared check, with what to add."""
    faults = []
    for top in ("apps", "crates"):
        for path in sorted((root / top).rglob("*.rs")):
            text = path.read_text(errors="replace")
            if "kani" not in text and "loom" not in text:
                continue
            rel = path.relative_to(root).as_posix()
            for tool, mark in MARKS.items():
                if mark not in bare(text) or rel in listed[tool]:
                    continue
                package = crate_of(root, path).name
                if tool == "kani":
                    names = ", ".join(f'"{n}"' for n in sorted(harnesses_of(text)[0]))
                    faults.append(f'{rel} has a Kani site and is a source of no check in {DECLARED}. Add:\n'
                                  f'  [[kani]]\n  package = "{package}"\n'
                                  f'  harnesses = [{names or chr(34) + "each function under #[kani::proof]" + chr(34)}]\n'
                                  f'  bound = "the sizes it is checked up to, in words"\n'
                                  f'  sources = ["{rel}", "each file of the functions it calls"]\n'
                                  f'(or add the file and its harnesses to the [[kani]] check of {package}, if their sources '
                                  f'are the same); then `scripts/bounded run --tool kani` and commit {RECORD}')
                else:
                    faults.append(f'{rel} has a loom site and is a source of no check in {DECLARED}. Add:\n'
                                  f'  [[loom]]\n  package = "{package}"\n  test = "the::tests::path"\n  scenarios = 1\n'
                                  f'  bound = "what the scenarios cover, in words"\n  crates = ["loom"]\n'
                                  f'  sources = ["{rel}", "each file of the functions it calls"]\n'
                                  f'then `scripts/bounded run --tool loom` and commit {RECORD}')
    return faults


def source_faults(root: Path, runs: list[Run]) -> list[str]:
    """A Kani or loom site that no check declares, a harness that is not
    listed, and a listed source that reaches a file or a crate that is not."""
    members: dict[str, Path] = {}
    for manifest in list((root / "crates").glob("*/Cargo.toml")) + list((root / "apps").glob("*/Cargo.toml")):
        members[manifest.parent.name.replace("-", "_")] = manifest.parent / "src"
    external: set[str] = set()
    if (root / "Cargo.lock").is_file():
        external = {p["name"].replace("-", "_") for p in tomllib.loads((root / "Cargo.lock").read_text())["package"]}
        external -= set(members)
    checks: dict[tuple, list[Run]] = {}
    for run in runs:
        if run.tool != "tlc":
            checks.setdefault((run.tool, run.more["package"], tuple(run.inputs)), []).append(run)
    listed = {tool: {path for (t, _, inputs) in checks for path in inputs if t == tool} for tool in MARKS}
    faults = site_faults(root, listed)
    for (tool, package, inputs), group in sorted(checks.items()):
        found: set[str] = set()
        crates = {c.replace("-", "_") for c in group[0].more["crates"]}
        for rel in inputs:
            path = root / rel
            if not path.is_file() or path.suffix != ".rs":
                continue
            if tool == "kani":
                names, all_read = harnesses_of(path.read_text())
                found |= names
                if not all_read:
                    faults.append(f"{rel}: a #[kani::proof] whose function's name this check cannot read; "
                                  f"write it as `fn name`, or through a macro called as `name!(harness, …)`")
            files, used, unread = reaches(path, crate_of(root, path) / "src", members, external)
            for file in sorted(files):
                other = file.relative_to(root).as_posix()
                if other not in inputs:
                    faults.append(f'{tool} {package}: {rel} uses {other}, which is not among its sources. '
                                  f'Add "{other}" to `sources` of that check in {DECLARED}')
            for name in sorted(used - crates):
                faults.append(f'{tool} {package}: {rel} uses the crate {name}, which is not among its crates. '
                              f'Add "{name.replace("_", "-")}" to `crates` of that check in {DECLARED}')
            for what in unread:
                faults.append(f"{tool} {package}: {rel} has {what}, which this check cannot follow; write the path out")
        if tool == "kani":
            stated = {run.more["harness"] for run in group}
            for name in sorted(found - stated):
                faults.append(f'kani {package}: the harness {name} is in the sources and not declared. Add "{name}" '
                              f'to `harnesses` of that check in {DECLARED}, then `scripts/bounded run --tool kani`')
            for name in sorted(stated - found):
                faults.append(f"kani {package}: the harness {name} is declared and in none of its sources")
    return faults


def citations(root: Path) -> dict[str, list[tuple[str, str]]]:
    """Each model and configuration that a document or a source names: where, and in which paragraph."""
    files: list[Path] = []
    for top in CITING:
        path = root / top
        if path.is_file():
            files.append(path)
        elif path.is_dir():
            files += [p for p in path.rglob("*") if p.suffix in (".md", ".rs", ".py", ".toml") and p.is_file()]
    found: dict[str, list[tuple[str, str]]] = {}
    for path in sorted(files):
        text = path.read_text(errors="replace")
        if ".tla" not in text and ".cfg" not in text:
            continue
        rel = path.relative_to(root).as_posix()
        for paragraph in re.split(r"\n\s*\n", text):
            rows = paragraph.splitlines() if paragraph.lstrip().startswith(("|", "#")) else [paragraph]
            for row in rows:
                for match in CITED.finditer(row):
                    name = match.group(0) if match.group(3) == "cfg" or match.group(2) else match.group(1) + ".tla"
                    found.setdefault(name, []).append((rel, row))
    return found


# What a paragraph says of a configuration no run of which has ended.
UNENDED = ("did not finish", "not finished", "did not end", "never ended", "has not ended", "not done")


def cite_faults(runs: list[Run], extra: dict, cited: dict[str, list[tuple[str, str]]]) -> list[str]:
    """A document or a source that names a model or a configuration which is
    not declared, or names a planned one without saying so."""
    models = {run.more["model"] for run in runs if run.tool == "tlc"}
    configs = {run.name for run in runs if run.tool == "tlc"}
    planned = set(extra["cited"].get("planned", []))
    faults = []
    for name, places in sorted(cited.items()):
        model = name.split(".")[0]
        for rel, row in places:
            if name.endswith(".tla") and name.count(".") == 1:
                if model in models:
                    continue
                if name not in planned:
                    faults.append(f"{rel} cites {name}, and no such model is declared. If it is not written yet, "
                                  f"add \"{name}\" to [cited] planned in {DECLARED} and say `planned` where it is cited")
                elif "planned" not in row.lower():
                    faults.append(f"{rel} cites {name}, which is not written: say `planned` in that paragraph or row")
            elif name in extra.get("never_ended", {}):
                if not any(words in row.lower() for words in UNENDED):
                    faults.append(f"{rel} cites {name}, of which no run has ended: say `did not finish` in that "
                                  f"paragraph or row, so that nothing is claimed of it")
            elif name.endswith(".cfg") and model in models and name not in configs:
                faults.append(f"{rel} cites {name}, and no such configuration is declared")
    for name in sorted(planned):
        if name[:-4] in models:
            faults.append(f"[cited] planned lists {name}, which is a declared model now: take it out, "
                          f"and `planned` out of the documents that cite it")
        elif name not in cited:
            faults.append(f"[cited] planned lists {name}, which nothing cites")
    return sorted(set(faults))


def record_faults(root: Path, runs: list[Run], record: dict, tools: dict[str, str],
                  cited: dict[str, list[tuple[str, str]]]) -> list[str]:
    """A run without a record of its current inputs, a line a run did not
    write, and a record of a run nobody declares."""
    faults = []
    for run in runs:
        entry = record["runs"].get(run.key)
        if not all((root / path).is_file() for path in run.inputs):
            continue
        cites = ""
        if run.tool == "tlc":
            documents = {rel for name in (run.more["model"] + ".tla", run.name) for rel, _ in cited.get(name, [])}
            cites = f"; {len(documents)} files cite it" if documents else ""
        if entry is None:
            faults.append(f"{run.key}: not recorded{cites}")
        elif entry.get("seal") != seal(run.key, entry):
            faults.append(f"{run.key}: its line in {RECORD} is not as a run wrote it")
        elif entry["inputs"] != run.digest(root, tools):
            faults.append(f"{run.key}: recorded for other inputs (its files, what it must say or the tool changed){cites}")
    for key in sorted(set(record["runs"]) - {run.key for run in runs}):
        faults.append(f"{RECORD} has {key}, which {DECLARED} does not declare: `scripts/bounded run` takes it out")
    return faults


def check(root: Path) -> int:
    runs, extra, tools = declared(root), settings(root), tool_identities(root)
    record, cited = read_record(root), citations(root)
    faults = spec_faults(root, runs, extra) + source_faults(root, runs) + cite_faults(runs, extra, cited)
    stale = record_faults(root, runs, record, tools, cited)
    for fault in faults + stale:
        print(f"bounded: {fault}")
    today = datetime.date.today()
    for run in runs:
        entry = record["runs"].get(run.key)
        if run.slow and entry:
            age = (today - datetime.date.fromisoformat(entry["on"])).days
            print(f"bounded: slow set: {run.key} was run on {entry['on']} ({age} days ago) and took {entry['seconds']} s")
    for name, why in sorted(extra["never_ended"].items()):
        print(f"bounded: no run of {name} has ended, so nothing is claimed of it: {why}")
    if faults or stale:
        if stale:
            slow = any(run.slow and any(fault.startswith(run.key + ":") for fault in stale) for run in runs)
            print("bounded: run `scripts/bounded run`" + (" and `scripts/bounded run --slow`" if slow else "")
                  + f", then commit {RECORD}")
        return 1
    count = {tool: sum(run.tool == tool for run in runs) for tool in TOOLS}
    print(f"bounded: {len(runs)} runs are recorded for their current inputs "
          f"(tlc {count['tlc']}, kani {count['kani']}, loom {count['loom']}); each was checked up to its bound, no further")
    return 0


if __name__ == "__main__":
    # Run as a program it would do nothing and exit 0, which reads as a pass (#1141).
    raise SystemExit("scripts/bounded_checks.py is a module: run scripts/bounded")

"""Run directly with python3 -I kb_execution_replay.py /path/to/writfold."""
import hashlib
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory


if not __debug__:
    raise SystemExit("run without -O so that fixture assertions are checked")

BINARY = Path(sys.argv[1]).resolve()
PLAN = '''schema = "writfold-plan/1"
name = "change"
description = "check design then implement"
steps = ["design: design premise=TASK-1", "implement: unit"]
'''


def call(cwd, *args, exit=0, **env):
    result = subprocess.run(args, cwd=cwd, text=True, capture_output=True, env={
        "PATH": "/usr/bin:/bin", "HOME": str(cwd.parent), "GIT_CONFIG_NOSYSTEM": "1",
        "GIT_AUTHOR_NAME": "fixture", "GIT_AUTHOR_EMAIL": "test@example.invalid",
        "GIT_COMMITTER_NAME": "fixture", "GIT_COMMITTER_EMAIL": "test@example.invalid",
        **env,
    })
    assert result.returncode == exit, (cwd, result)
    return result.stderr if exit == 3 else result.stdout


def git(repo, *args):
    return call(repo, "git", *args).strip()


def commit(repo):
    git(repo, "add", "-A")
    git(repo, "commit", "-qm", "fixture")


def kb(pair, *args, exit=0):
    text = call(pair / "service", BINARY, "kb", *args, "--json", exit=exit,
                WRITFOLD_KB=str(pair / "kb"))
    return text if exit == 3 else json.loads(text)


def record(pair):
    service, store = pair / "service", pair / "kb"
    for repo in (service, store):
        repo.mkdir(parents=True)
        git(repo, "init", "-qb", "main")
    (service / "src").mkdir()
    (service / "src/app.txt").write_text("ok\n")
    (service / ".writfold/gates").mkdir(parents=True)
    for gate in ("design", "unit"):
        (service / f".writfold/gates/{gate}.toml").write_text(f'''schema = "writfold-gate/1"
id = "{gate}"
version = 1
class = "mechanical"
argv = ["sh", "-ec", "echo {gate} >> ../../calls; grep -qx ok src/app.txt"]
timeout_seconds = 30
scope = ["src/**"]
accept = ["satisfied"]
''')
    commit(service)
    call(store, BINARY, "kb", "init")
    (store / ".writfold/plans").mkdir(parents=True, exist_ok=True)
    (store / ".writfold/plans/change.toml").write_text(PLAN)
    call(store, BINARY, "kb", "record", "ticket", "TASK-1", "--title", "Report status",
         "--status", "todo", "--summary", "one module")
    commit(store)
    run = kb(pair, "checkpoint", "--new-run", "--project", "service", "--task", "change",
             "--note", "start")["rows"][0]["id"]
    kb(pair, "plan", "set", "change")
    kb(pair, "gate", "run", "design")
    kb(pair, "plan", "advance")
    commit(store)
    return run


def recorded(pair, run):
    store = pair / "kb"
    folder = store / "runs" / run
    splice = folder / "plan/splice-change.1.json"
    template = json.loads(splice.read_text())["template"]
    digest = hashlib.sha256(PLAN.encode()).hexdigest()
    assert template["digest"] == f"sha256:{digest}"
    assert (folder / f"plan/templates/{digest}.toml").read_text() == PLAN
    pin_file, = (folder / "policy").glob("pin-*.json")
    pin = json.loads(pin_file.read_text())
    assert pin["covers"] == [splice.name]
    gates = {g["gate"]: g["definition"] for g in pin["gates"]}
    assert gates.keys() == {"design", "unit"}
    done = json.loads((folder / "plan/done-change.1~design.json").read_text())
    met, = done["met"]
    premise, = done["premises"]
    assert done["node"] == "change#1/design" and premise["record"] == "TASK-1"
    assert premise["blob"] == git(store, "rev-parse", "HEAD:" + premise["path"])
    receipt = json.loads((store / met["evidence"]).read_text())
    assert receipt["run"] == done["run"] == pin["run"] == run
    assert met["gate"] == receipt["gate"] == "design" and met["standing"] == "satisfied"
    assert met["definition"] == gates["design"] == receipt["definition"]["digest"]
    assert met["content"] == receipt["subject"]["scope"]
    assert receipt["subject"]["commit"] == git(pair / "service", "rev-parse", "HEAD")
    assert receipt["result"]["outcome"] == "pass" and receipt["result"]["exit_code"] == 0
    return done


def clone(src, dest):
    dest.parent.mkdir(exist_ok=True)
    git(dest.parent, "clone", "-q", "--no-local", src, dest.name)


def sources(seed, case, done):
    # Commit each perturbation once, never dirty a reader or vary two inputs together.
    repos = {name: seed / name for name in ("service", "kb")}
    if case in ("premise", "subject", "malformed"):
        name = "service" if case == "subject" else "kb"
        repo = seed.parent / case / name
        clone(repos[name], repo)
        if case == "premise":
            ticket = repo / done["premises"][0]["path"]
            ticket.write_text(ticket.read_text().replace("one module", "two modules"))
        elif case == "subject":
            (repo / "src/app.txt").write_text("changed\n")
        else:
            (repo / done["met"][0]["evidence"]).write_text("{")
        commit(repo)
        repos[name] = repo
    return repos


def files(pair):
    return {p.relative_to(pair): (p.read_bytes(), p.stat().st_ctime_ns)
            for p in pair.rglob("*") if ".git" not in p.parts and p.is_file()}


def row(answer, name):
    found, = (r for r in answer["rows"] if r["id"] == name)
    return found


def detail(entry, label):
    found, = (m for m in entry["more"] if m["label"] == label)
    return found


def verdicts(answer):
    # Keep row identities, evidence paths, flags, obligations and coverage, not
    # notes, display lines, the recorded worktree or the local SQLite path.
    rows = []
    for entry in answer["rows"]:
        details = [(m["label"], m.get("status"), m["flags"], m["path"],
                    m["text"] if m["label"] in ("next", "premise", "why") else None)
                   for m in entry["more"]]
        rows.append((entry["kind"], entry["id"], entry["status"], entry["flags"],
                     entry["path"], entry.get("accept"), details))
    return answer["trailer"], rows


def replay(pair, repos, case, done, standing, stale):
    for name, source in repos.items():
        clone(source, pair / name)
        assert not git(pair / name, "status", "--porcelain")
    before = files(pair)
    run = done["run"]
    broken = case == "malformed"
    index = kb(pair, "index", "rebuild", exit=2 if broken else 0)
    assert index["trailer"]["index"] == "rebuilt"
    assert index["trailer"]["unreadable"] == int(broken)
    if case == "waiver":
        refusal = kb(pair, "gate", "waive", "unit", "--reason", "diagnostic",
                     "--by", "fixture", "--run", run, exit=3)
        assert "gate unit does not accept a waiver" in refusal
    plan = kb(pair, "plan", "status", "--gates", "--run", run, exit=2 if stale else 0)
    gates = kb(pair, "gate", "status", "--run", run, exit=2)
    packet = kb(pair, "resume", run, "--packet", exit=2 if broken else 0)
    assert files(pair) == before, f"worktree write in {pair}"
    assert (pair.parent / "calls").read_text() == "design\n", f"checker reran in {pair}"
    assert not (pair / "kb/.git/writfold/current-run").exists()
    assert plan["trailer"]["policy"] == "same" and plan["trailer"]["summary"] == "incomplete"
    assert plan["trailer"]["counts"]["current_owed"] == 1
    step = row(plan, done["node"])
    assert step["status"] == "done" and ("stale" in step["flags"]) == stale
    assert json.loads((pair / "kb" / step["path"]).read_text()) == done
    assert detail(step, "gate")["status"] == standing
    premise = done["premises"][0]
    reading = detail(step, "premise")
    assert reading["path"] == premise["path"]
    if case == "premise":
        now = git(pair / "kb", "rev-parse", "HEAD:" + premise["path"])
        assert now != premise["blob"]
        assert reading["text"] == f'TASK-1 [moved] recorded {premise["blob"][:8]}, now {now[:8]}'
    else:
        assert reading["text"] == "TASK-1 [held]"
    assert row(packet, run)["kind"] == "run"
    assert packet["trailer"]["packet"] == ("partial" if broken else "complete")
    implement = row(plan, "change#1/implement")
    assert detail(implement, "gate")["status"] == "open"
    next_check = detail(implement, "next")["text"]
    # dev.75 predates the explicit run suffix (#420); a named run must match.
    command = "writfold kb gate run unit"
    assert next_check in (command, f"{command} --run {run}")
    resumed = row(packet, "change#1/implement")
    assert ("stale" in resumed["flags"]) == stale
    assert implement["status"] == resumed["status"] == "current"
    assert detail(resumed, "next")["text"] == next_check
    for view in (gates, packet):
        unit = row(view, "unit")
        assert unit["status"] == "open" and unit["accept"] == ["satisfied"]
        assert detail(unit, "next")["text"] == next_check
        design = row(view, "design")
        assert design["status"] == standing
        if case == "subject":
            assert "src/app.txt" in detail(design, "why")["text"]
        receipt = done["met"][0]["evidence"]
        if broken:
            invalid = row(view, Path(receipt).stem)
            assert invalid["status"] == "invalid" and invalid["path"] == receipt
        else:
            assert design["path"] == receipt
    return tuple(verdicts(answer) for answer in (index, plan, gates, packet))


with TemporaryDirectory(prefix="wf-replay-") as directory:
    root = Path(directory)
    seed = root / "seed"
    run = record(seed)
    history = recorded(seed, run)
    original = files(seed)
    assert (root / "calls").read_text() == "design\n"
    for case, standing, stale in [
        ("unchanged", "satisfied", False), ("premise", "satisfied", True),
        ("subject", "stale", True), ("waiver", "satisfied", False), ("malformed", "open", True),
    ]:
        repos = sources(seed, case, history)
        first, second = [replay(root / f"{case}-{side}", repos, case, history, standing, stale)
                         for side in ("one", "two")]
        assert first == second, f"different readings for {case}"
        assert files(seed) == original, f"write to the original pair in {case}"
        print(f"{case}: both clones agree; design {standing}, step stale={stale}, unit open")

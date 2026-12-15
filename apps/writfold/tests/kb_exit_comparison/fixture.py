"""One writer, an explicitly declared subject, and independent cold readers."""
import json
import subprocess
import sys
from pathlib import Path

BINARY = Path(sys.argv[1]).resolve()
URL = "https://example.invalid/org/service.git"
LOOP = "fix#1/converge"
PREMISES = ["TASK-2", "TASK-1"]
LAST = 11


def call(cwd, *args, exit=0, **env):
    result = subprocess.run(args, cwd=cwd, text=True, capture_output=True, check=False, env={
        "PATH": "/usr/bin:/bin", "HOME": str(cwd.parent), "GIT_CONFIG_NOSYSTEM": "1",
        "GIT_AUTHOR_NAME": "fixture", "GIT_AUTHOR_EMAIL": "test@example.invalid",
        "GIT_COMMITTER_NAME": "fixture", "GIT_COMMITTER_EMAIL": "test@example.invalid",
        **env,
    })
    assert result.returncode == exit, (args, exit, result.returncode, result.stderr[:400],
                                       result.stdout[-800:])
    return result.stderr if exit in (1, 3) else result.stdout


def git(repo, *args):
    return call(repo, "git", *args).strip()


def commit(repo):
    git(repo, "add", "-A")
    git(repo, "commit", "-qm", "fixture")
    return git(repo, "rev-parse", "HEAD")


def kb(pair, *args, exit=0):
    text = call(pair / "service", BINARY, "kb", *args, "--json", exit=exit,
                WRITFOLD_KB=str(pair / "kb"))
    return text if exit in (1, 3) else json.loads(text)


def files(pair):
    return {p.relative_to(pair): (p.read_bytes(), p.stat().st_ctime_ns)
            for p in pair.rglob("*") if ".git" not in p.parts and p.is_file()}


def clone(seed, pair):
    pair.mkdir()
    for name in ("service", "kb"):
        git(pair, "clone", "-q", "--no-local", seed / name, name)
    git(pair / "service", "remote", "set-url", "origin", URL)
    before = files(pair)
    index = kb(pair, "index", "rebuild")["trailer"]
    assert index["index"] == "rebuilt" and index["unreadable"] == 0, index
    assert files(pair) == before
    return pair


def template(store, name, step):
    path = store / f".writfold/plans/{name}.toml"
    path.write_text(f'schema = "writfold-plan/1"\nname = "{name}"\nsteps = ["{step}"]\n')


def fixed(service, ids):
    (service / ".writfold/gates/fixed.toml").write_text(f'''schema = "writfold-gate/1"
id = "fixed"
version = 1
class = "mechanical"
argv = ["sh", "-ec", "echo fixed >> ../../calls; test -f ../pass"]
timeout_seconds = 30
scope = ["src/**"]
inputs = ["rules.txt"]
premises = {json.dumps(ids)}
''')


def setup(pair):
    service, store = pair / "service", pair / "kb"
    for repo in (service, store):
        repo.mkdir(parents=True)
        git(repo, "init", "-qb", "main")
    git(service, "remote", "add", "origin", URL)
    (service / "src").mkdir()
    (service / "src/app").write_text("initial\n")
    gates = service / ".writfold/gates"
    gates.mkdir(parents=True)
    (gates / "rules.txt").write_text("first\n")
    fixed(service, PREMISES)
    (gates / "guard.toml").write_text('''schema = "writfold-gate/1"
id = "guard"
version = 1
class = "mechanical"
argv = ["sh", "-ec", "echo guard >> ../../calls; echo audit > $1/log; exit 1", "guard", "{artifacts}"]
timeout_seconds = 30
scope = ["src/**"]
retain = ["log"]
''')
    commit(service)
    call(store, BINARY, "kb", "init")
    policy = store / ".writfold"
    for name in ("repos", "plans"):
        (policy / name).mkdir(parents=True, exist_ok=True)
    (policy / "repos/service.toml").write_text(
        f'schema = "writfold-repo/1"\nname = "service"\nurl = "{URL}"\n')
    template(store, "fix", f"converge: guard fixed loop=attempt max={LAST}")
    template(store, "attempt", "change: use=prep")
    template(store, "prep", "inspect:")
    template(store, "other", "detour:")
    for name in PREMISES:
        call(store, BINARY, "kb", "record", "ticket", name, "--title", name,
             "--status", "todo", "--summary", "old premise")
    commit(store)
    run = kb(pair, "checkpoint", "--new-run", "--project", "service", "--task", "fix",
             "--note", "start")["rows"][0]["id"]
    kb(pair, "plan", "set", "fix")
    return run


def record(pair):
    """Each `again` records the exit read *before* that round, not its result."""
    run = setup(pair)
    service, store = pair / "service", pair / "kb"
    for rank in range(2, LAST + 1):
        kb(pair, "plan", "advance")  # prep
        kb(pair, "plan", "advance")  # attempt
        if rank == 2:
            kb(pair, "gate", "run", "guard", exit=2)
            receipt = kb(pair, "gate", "run", "fixed", exit=2)["rows"][0]["path"]
            premise = json.loads((store / receipt).read_text())["premises"][0]
        elif rank == 3:
            kb(pair, "plan", "use", "other")  # ordinal 3 isn't a round
            kb(pair, "plan", "advance")
        elif rank == 4:
            fixed(service, PREMISES[::-1])  # same definition, no new receipt
        elif rank == 5:
            template(store, "prep", "inspect-again:")
        elif rank == 6:
            (service / "src/app").write_text("dirty, same HEAD\n")
            kb(pair, "gate", "run", "fixed", exit=2)
        elif rank == 7:
            (service / ".writfold/gates/rules.txt").write_text("second\n")
            kb(pair, "plan", "repin", "--reason", "new rules", "--by", "fixture")
            kb(pair, "gate", "run", "fixed", exit=2)
        elif rank == 8:
            ticket = store / premise["path"]
            ticket.write_text(ticket.read_text().replace("old premise", "new premise"))
            kb(pair, "gate", "run", "fixed", exit=2)
        elif rank == 9:
            (pair / "pass").touch()  # flaky rerun; guard still owed
            kb(pair, "gate", "run", "guard", exit=2)
            kb(pair, "gate", "run", "fixed")
        elif rank == 10:
            # Same basename and HEAD, but no longer the declared repository.
            git(service, "remote", "set-url", "origin", "https://other.invalid/service.git")
        elif rank == 11:
            git(service, "remote", "set-url", "origin", URL)
        kb(pair, "plan", "again")
    kb(pair, "plan", "advance")
    kb(pair, "plan", "advance")
    refusal = kb(pair, "plan", "again", exit=3)
    assert f"has used its {LAST} rounds" in refusal, refusal
    commit(service)
    commit(store)
    return run

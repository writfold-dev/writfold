"""A real failed gate, an applicable pass and a done step with a pinned task."""
import json
import subprocess
import sys
from pathlib import Path

BINARY = Path(sys.argv[1]).resolve()
URL = "https://example.invalid/org/service.git"
DESIGN, OPTIONAL, IMPLEMENT, INVESTIGATE, REVIEW = (
    f"change#1/{step}" for step in ("design", "optional", "implement", "investigate", "review")
)
ORIGINAL = (IMPLEMENT, INVESTIGATE, REVIEW)
STRATEGY = (INVESTIGATE, IMPLEMENT, REVIEW)
SAME_CURRENT = (IMPLEMENT, REVIEW, INVESTIGATE)
REQUIRED = ("notes#2/document", "release#3/check", "release#3/publish")
BY = "reviewer"
REASON = "Reproduce the failure before attempting the fix"


def call(cwd, *args, exit=0, **env):
    result = subprocess.run(args, cwd=cwd, text=True, capture_output=True, env={
        "PATH": "/usr/bin:/bin", "HOME": str(cwd.parent), "GIT_CONFIG_NOSYSTEM": "1",
        "GIT_AUTHOR_NAME": "fixture", "GIT_AUTHOR_EMAIL": "test@example.invalid",
        "GIT_COMMITTER_NAME": "fixture", "GIT_COMMITTER_EMAIL": "test@example.invalid",
        **env,
    })
    assert result.returncode == exit, (args, exit, result.returncode, result.stderr[:500],
                                       result.stdout[-800:])
    return result.stderr if exit in (1, 3) else result.stdout


def git(repo, *args):
    return call(repo, "git", *args).strip()


def commit(repo):
    git(repo, "add", "-A")
    git(repo, "commit", "--allow-empty", "-qm", "fixture")
    return git(repo, "rev-parse", "HEAD")


def files(pair):
    return {p.relative_to(pair): (p.read_bytes(), p.stat().st_ctime_ns)
            for p in pair.rglob("*") if ".git" not in p.parts and p.is_file()}


def proposal(run, parent, order, reason=REASON):
    args = ["--run", run, "--parent", parent, "--by", BY, "--reason", reason]
    for path in order:
        args.extend(["--step", path])
    return args


class Run:
    def __init__(self, pair, run):
        self.pair = pair
        self.store = pair / "kb"
        self.run = run
        month = f"{run[4:8]}-{run[8:10]}"
        self.plan_dir = self.store / "runs" / month / run / "plan"

    def kb(self, *args, exit=0, text=False):
        output = call(self.pair / "service", BINARY, "kb", *args, *([] if text else ["--json"]),
                      exit=exit, WRITFOLD_KB=str(self.store))
        return output if text or exit in (1, 3) else json.loads(output)

    def plan(self, *args, **kwargs):
        return self.kb("plan", *args, "--run", self.run, **kwargs)

    def clone(self, name):
        dest = self.pair.parent / name
        dest.mkdir()
        for repo in ("service", "kb"):
            git(dest, "clone", "-q", "--no-local", self.pair / repo, repo)
        git(dest / "service", "remote", "set-url", "origin", URL)
        reader = Run(dest, self.run)
        before = files(dest)
        rebuilt = reader.kb("index", "rebuild")["trailer"]
        assert rebuilt["index"] == "rebuilt" and rebuilt["unreadable"] == 0, rebuilt
        assert files(dest) == before
        assert not (reader.store / ".git/writfold/current-run").exists()
        return reader

    def move_task(self):
        done = json.loads(next(self.plan_dir.glob("done-change.1~design*.json")).read_text())
        premise, = done["premises"]
        ticket = self.store / premise["path"]
        ticket.write_text(ticket.read_text().replace("one module", "two modules"))
        commit(self.store)
        assert premise["blob"] != git(self.store, "rev-parse", "HEAD:" + premise["path"])


def setup(pair, *, required=False, review="review:"):
    service, store = pair / "service", pair / "kb"
    for repo in (service, store):
        repo.mkdir(parents=True)
        git(repo, "init", "-qb", "main")
    git(service, "remote", "add", "origin", URL)
    (service / "src").mkdir()
    (service / "src/app").write_text("broken\n")
    gates = service / ".writfold/gates"
    gates.mkdir(parents=True)
    for gate, expected in (("design", "broken"), ("unit", "fixed"), ("repro", "broken")):
        (gates / f"{gate}.toml").write_text(f'''schema = "writfold-gate/1"
id = "{gate}"
version = 1
class = "mechanical"
argv = ["sh", "-ec", "echo {gate} >> ../calls; grep -qx {expected} src/app"]
timeout_seconds = 30
scope = ["src/**"]
''')
    commit(service)
    call(store, BINARY, "kb", "init")
    policy = store / ".writfold"
    for name in ("repos", "plans"):
        (policy / name).mkdir(parents=True, exist_ok=True)
    (policy / "repos/service.toml").write_text(
        f'schema = "writfold-repo/1"\nname = "service"\nurl = "{URL}"\n')
    plans = policy / "plans"
    for name, steps in {
        "change": ["design: design premise=TASK-1", "optional:", "implement: unit",
                   "investigate: repro", review],
        "notes": ["document:"], "release": ["check:", "publish:"], "probe": ["trace:"],
    }.items():
        (plans / f"{name}.toml").write_text(
            f'schema = "writfold-plan/1"\nname = "{name}"\nsteps = {json.dumps(steps)}\n')
    if required:
        (plans / "required.toml").write_text('''schema = "writfold-plan-required/1"
end = ["notes", "release"]
skipped_from = ["operator", "unwitnessed"]
unskippable = ["release"]
''')
    else:
        (plans / "required.toml").write_text('''schema = "writfold-plan-required/1"
skipped_from = ["operator", "unwitnessed"]
''')
    call(store, BINARY, "kb", "record", "ticket", "TASK-1", "--title", "Design",
         "--status", "todo", "--summary", "one module")
    commit(store)
    checkpoint = call(service, BINARY, "kb", "checkpoint", "--new-run", "--project", "service",
                      "--task", "change", "--note", "start", "--json", WRITFOLD_KB=str(store))
    h = Run(pair, json.loads(checkpoint)["rows"][0]["id"])
    h.plan("set", "change")
    h.kb("gate", "run", "design", "--run", h.run)
    h.plan("advance")
    h.plan("skip", "--reason", "No preview requested", "--by", "author")
    h.kb("gate", "run", "unit", "--run", h.run, exit=2)
    h.kb("gate", "run", "repro", "--run", h.run)
    commit(store)
    return h

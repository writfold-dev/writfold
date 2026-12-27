#!/usr/bin/env python3
"""Count what collides when N writers use one Git-native KB, in three layouts.

  worktrees  the KB in the repository, a linked worktree and a branch each,
             branches merged into main at the end
  shared     one KB clone beside the code, every writer in the same work tree,
             each commits `git add -A` and pulls/pushes against a bare remote
  clones     a clone each; commit, pull --rebase, push after every round

Throwaway repositories only. Counts first, time second.
"""
import collections
import json
import os
import random
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time

CORES = os.environ.get("CORES", "0-1")
W = os.environ.get("WRITFOLD", "writfold")
BASE = os.environ.get("MEASURE_BASE") or tempfile.mkdtemp(prefix="writfold-measure-")
ENV = dict(os.environ)
ENV.update(HOME=f"{BASE}/home", GIT_CONFIG_GLOBAL=f"{BASE}/home/gitconfig", GIT_CONFIG_NOSYSTEM="1",
           GIT_TERMINAL_PROMPT="0")
for k in ("WRITFOLD_KB", "WRITFOLD_SESSION", "CLAUDE_PROJECT_DIR"):
    ENV.pop(k, None)

LOG = []
LOCK = threading.Lock()


def sh(args, cwd, env=None, agent=None, what=None):
    t = time.monotonic()
    p = subprocess.run(["taskset", "-c", CORES, "nice", *args], cwd=cwd, env=env or ENV, capture_output=True, text=True)
    dt = time.monotonic() - t
    row = dict(agent=agent, what=what or " ".join(args[:3]), rc=p.returncode, ms=round(dt * 1000, 1),
               out=p.stdout[-1500:], err=p.stderr[-800:], t=time.time())
    with LOCK:
        LOG.append(row)
    return p, row


def git(cwd, *a, agent=None, what=None):
    return sh(["git", *a], cwd, agent=agent, what=what or ("git " + a[0]))


def kb(cwd, kbdir, session, *a, agent=None, what=None):
    env = dict(ENV)
    env["WRITFOLD_SESSION"] = session
    args = [W, "kb", *a]
    if kbdir:
        args += ["--kb", kbdir]
    return sh(args, cwd, env=env, agent=agent, what=what or ("kb " + a[0]))


GATE = """schema = "writfold-gate/1"
id = "%s"
version = 1
class = "mechanical"
argv = ["true"]
workdir = "."
timeout_seconds = 10
scope = [%s]
description = "always passes"
"""
PLAN = """schema = "writfold-plan/1"
name = "work"
description = "implement, check, wrap"
steps = [
  "implement:",
  "check: ok",
  "wrap:",
]
"""


def seed(path, with_code=True):
    os.makedirs(path)
    git(path, "init", "-q", ".")
    sh([W, "kb", "init", "."], path)
    os.makedirs(f"{path}/.writfold/gates", exist_ok=True)
    os.makedirs(f"{path}/.writfold/plans", exist_ok=True)
    open(f"{path}/.writfold/gates/ok.toml", "w").write(GATE % ("ok", '"src/**"'))
    open(f"{path}/.writfold/gates/whole.toml", "w").write(GATE % ("whole", '"**"'))
    open(f"{path}/.writfold/plans/work.toml", "w").write(PLAN)
    if with_code:
        os.makedirs(f"{path}/src")
        open(f"{path}/src/base.txt", "w").write("base\n")
    git(path, "add", "-A")
    git(path, "commit", "-qm", "seed")
    # shared records every writer may touch
    kb(path, None, "seed", "record", "ticket", "SHARED-1", "--title", "a shared ticket")
    kb(path, None, "seed", "record", "ticket", "SHARED-2", "--title", "another shared ticket")
    kb(path, None, "seed", "record", "asset", "shared-svc", "--kind", "service", "--name", "Shared service")
    p, _ = kb(path, None, "seed", "checkpoint", "--new-run", "--project", "demo", "--task", "shared run",
              "--note", "started on the first machine")
    shared_run = re.search(r"runs/(run-[0-9TZ]+-[0-9a-f]+)", p.stdout).group(1)
    kb(path, None, "seed", "plan", "set", "work", "--run", shared_run)
    git(path, "add", "-A")
    git(path, "commit", "-qm", "seed records")
    return shared_run


class Agent:
    def __init__(self, i, work, kbdir, code, shared_run, rounds, rng, commit, sync):
        self.i, self.work, self.kbdir, self.code = i, work, kbdir, code
        self.shared_run, self.rounds, self.rng = shared_run, rounds, rng
        self.commit, self.sync = commit, sync
        self.name = f"a{i}"
        self.run = None
        self.expected_entries = 0
        self.shared_entries = 0
        self.in_round = False
        self.commits = []

    def k(self, *a, what=None):
        if not getattr(self, "own_commit", False):
            return kb(self.work, self.kbdir, self.name, *a, agent=self.name, what=what)
        # prototype: the verb and a commit of exactly its paths, under one lock
        import fcntl
        root = self.kbdir or self.work
        with open(f"{root}/.git/proto.lock", "w") as lk:
            fcntl.flock(lk, fcntl.LOCK_EX)
            res = kb(self.work, self.kbdir, self.name, *a, agent=self.name, what=what)
            st, _ = git(root, "status", "--porcelain", "-uall", "-z", what="proto: status")
            paths = [e[3:] for e in st.stdout.split("\0") if e]
            if paths:
                git(root, "add", "--", *paths, agent=self.name, what="proto: git add paths")
                git(root, "commit", "-q", "--only", "-m", f"kb: {what or a[0]} ({self.name})", "--", *paths,
                    agent=self.name, what="proto: git commit --only")
                with LOCK:
                    self.commits.append(paths)
        return res

    def go(self):
        p, _ = self.k("checkpoint", "--new-run", "--project", "demo", "--task", f"task of {self.name}",
                      "--note", f"{self.name} starts", what="kb new-run")
        m = re.search(r"runs/(run-[0-9TZ]+-[0-9a-f]+)", p.stdout)
        if not m:
            return
        self.run = m.group(1)
        self.expected_entries = 1
        self.k("plan", "set", "work", what="kb plan set")
        for r in range(self.rounds):
            self.in_round = True
            # the writer's own work
            if self.code:
                os.makedirs(f"{self.code}/src/{self.name}", exist_ok=True)
                open(f"{self.code}/src/{self.name}/f{r}.txt", "w").write(f"{self.name} {r}\n")
                if self.code != self.work or self.kbdir:
                    git(self.code, "add", "-A", agent=self.name)
                    git(self.code, "commit", "-qm", f"{self.name} code {r}", agent=self.name)
            p, row = self.k("checkpoint", "--note", f"{self.name} round {r}", what="kb checkpoint own")
            self.expected_entries += row["rc"] == 0
            repo = ["--repo", self.code] if self.kbdir else []
            self.k("gate", "run", "ok", *repo, what="kb gate run")
            self.k("gate", "run", "whole", *repo, what="kb gate run whole")
            self.k("record", "ticket", f"AG{chr(65 + self.i)}-{r}", "--title", f"ticket {r} of {self.name}",
                   what="kb record ticket own")
            self.k("observe", "--source", "web", "--locator", f"https://example.invalid/{self.name}/{r}",
                   "--status", "ok", "--note", "seen", what="kb observe")
            if r in (1, 3):
                self.k("plan", "advance", what="kb plan advance")
            # what two writers may both touch
            x = self.rng.random()
            if not getattr(self, "touch", True):
                pass
            elif x < 0.34:
                state = self.rng.choice(["in-progress", "investigating", "todo"])
                self.k("status", f"SHARED-{1 + self.i % 2}", "--set", state, what="kb status shared ticket")
            elif x < 0.67:
                p, row = self.k("checkpoint", "--run", self.shared_run, "--note",
                                f"{self.name} on the shared run, round {r}", what="kb checkpoint shared run")
                self.shared_entries += row["rc"] == 0
                # --run makes the shared run current: go back to our own
                self.k("resume", self.run, "--here", what="kb resume --here")
            else:
                self.k("record", "asset", "auth-cache", "--kind", "service", "--name",
                       f"Auth cache as {self.name} saw it", what="kb record asset same id")
            self.in_round = False
            if self.commit:
                self.commit(self, r)
            if self.sync and r % 2 == 1:
                self.sync(self, r)
        if self.sync:
            self.sync(self, self.rounds)


def kind_of(path):
    b = os.path.basename(path)
    if b == "checkpoint.md":
        return "checkpoint.md"
    if b == "writfold-run.json":
        return "run sidecar"
    if b == "manifest.json":
        return "run manifest"
    if "/plan/" in path:
        return "plan event"
    if "/gates/" in path:
        return "gate receipt"
    if "/observed/" in path:
        return "observation"
    if "/policy/" in path:
        return "policy pin"
    if path.startswith("ktlo/"):
        return "ticket"
    if path.startswith("inventory/assets/"):
        return "asset"
    if path.startswith("src/"):
        return "code"
    return "other"


def conflicted(cwd):
    p, _ = git(cwd, "diff", "--name-only", "--diff-filter=U")
    return [l for l in p.stdout.splitlines() if l]


def run_agents(agents):
    ts = [threading.Thread(target=a.go) for a in agents]
    for t in ts:
        t.start()
    for t in ts:
        t.join()


def checkpoint_entries(root, run):
    try:
        return len(re.findall(r"^## 20", open(f"{root}/runs/{run}/checkpoint.md").read(), re.M))
    except OSError:
        return -1


# ---------------------------------------------------------------- worktrees
def layout_worktrees(n, rounds, top, seedn):
    main = f"{top}/repo"
    shared_run = seed(main)
    out = collections.Counter()
    agents = []

    def commit(a, r):
        git(a.work, "add", "-A", agent=a.name)
        git(a.work, "commit", "-qm", f"{a.name} round {r}", agent=a.name)

    for i in range(n):
        wt = f"{top}/wt{i}"
        git(main, "worktree", "add", "-q", "-b", f"agent{i}", wt, "main")
        agents.append(Agent(i, wt, None, wt, shared_run, rounds, random.Random(seedn * 100 + i), commit, None))
    run_agents(agents)
    # merge each branch into main, in order; count what Git cannot merge
    files = collections.Counter()
    merges = 0
    for a in agents:
        p, _ = git(main, "merge", "--no-edit", f"agent{a.i}", what="git merge branch")
        if p.returncode != 0:
            merges += 1
            for f in conflicted(main):
                files[kind_of(f)] += 1
            # go on as a hurried agent would: take the branch's side
            for f in conflicted(main):
                git(main, "checkout", "--theirs", "--", f)
            git(main, "add", "-A")
            git(main, "commit", "-qm", f"merge agent{a.i} (theirs)")
    out["merges with conflicts"] = merges
    out["merges"] = n
    lost = 0
    for a in agents:
        got = checkpoint_entries(main, a.run) if a.run else -1
        lost += max(0, a.expected_entries - got)
    want = 1 + sum(a.shared_entries for a in agents)
    got = checkpoint_entries(main, shared_run)
    out["shared run entries written"] = want
    out["shared run entries on main after merges (theirs)"] = got
    out["own-run entries missing on main"] = lost
    return out, files, agents, main


# ------------------------------------------------------------------- shared
def layout_shared(n, rounds, top, seedn):
    origin = f"{top}/origin.git"
    seedrepo = f"{top}/seed"
    shared_run = seed(seedrepo, with_code=False)
    git(top, "clone", "-q", "--bare", seedrepo, origin)
    kbdir = f"{top}/kb"
    git(top, "clone", "-q", origin, kbdir)
    code = f"{top}/code"
    os.makedirs(f"{code}/src")
    git(code, "init", "-q", ".")
    open(f"{code}/src/base.txt", "w").write("base\n")
    git(code, "add", "-A")
    git(code, "commit", "-qm", "code")
    out = collections.Counter()
    agents = []
    sweeps = []

    def commit(a, r):
        git(kbdir, "add", "-A", agent=a.name, what="git add -A (shared)")
        p, row = git(kbdir, "commit", "-qm", f"{a.name} round {r}", agent=a.name, what="git commit (shared)")
        if p.returncode == 0:
            h, _ = git(kbdir, "rev-parse", "HEAD")
            busy = [b.name for b in agents if b is not a and b.in_round]
            sweeps.append((a, h.stdout.strip(), busy))

    def sync(a, r):
        git(kbdir, "pull", "--rebase", "-q", agent=a.name, what="git pull --rebase (shared)")
        git(kbdir, "push", "-q", agent=a.name, what="git push (shared)")

    for i in range(n):
        wt = f"{top}/code{i}"
        git(code, "worktree", "add", "-q", "-b", f"agent{i}", wt)
        agents.append(Agent(i, wt, kbdir, wt, shared_run, rounds, random.Random(seedn * 100 + i), commit, sync))
    run_agents(agents)
    owner = {a.run: a.name for a in agents if a.run}
    foreign_commits = foreign_files = 0
    for a, h, busy in sweeps:
        p, _ = git(kbdir, "show", "--name-only", "--format=", h)
        others = set()
        nf = 0
        for f in p.stdout.splitlines():
            m = re.match(r"runs/(run-[^/]+)/", f)
            who = owner.get(m.group(1)) if m else None
            t = re.match(r"ktlo/\d+/ag([a-j])-", f)
            who = who or (f"a{ord(t.group(1)) - 97}" if t else None)
            if who and who != a.name:
                others.add(who)
                nf += 1
        if nf:
            foreign_commits += 1
            foreign_files += nf
            if set(busy) & others:
                out["commits holding files of a writer that was mid-round"] += 1
    out["commits"] = len(sweeps)
    out["commits holding another writer's files"] = foreign_commits
    out["another writer's files in those commits"] = foreign_files
    lost = 0
    for a in agents:
        got = checkpoint_entries(kbdir, a.run) if a.run else -1
        lost += max(0, a.expected_entries - got)
    out["own-run entries missing"] = lost
    out["shared run entries written"] = 1 + sum(a.shared_entries for a in agents)
    out["shared run entries in the tree"] = checkpoint_entries(kbdir, shared_run)
    p, _ = git(kbdir, "status", "--short")
    out["files left dirty at the end"] = len(p.stdout.splitlines())
    p, _ = git(kbdir, "rev-list", "--count", "origin/main..HEAD")
    out["commits never pushed"] = int(p.stdout.strip() or 0)
    return out, collections.Counter(), agents, kbdir


# ------------------------------------------------------------------- clones
def layout_clones(n, rounds, top, seedn):
    origin = f"{top}/origin.git"
    seedrepo = f"{top}/seed"
    shared_run = seed(seedrepo)
    git(top, "clone", "-q", "--bare", seedrepo, origin)
    out = collections.Counter()
    files = collections.Counter()
    agents = []

    def commit(a, r):
        git(a.work, "add", "-A", agent=a.name)
        git(a.work, "commit", "-qm", f"{a.name} round {r}", agent=a.name)

    def sync(a, r):
        for attempt in range(6):
            p, _ = git(a.work, "pull", "--rebase", "-q", agent=a.name, what="git pull --rebase")
            if p.returncode != 0:
                cf = conflicted(a.work)
                with LOCK:
                    out["pulls stopped by a conflict"] += 1
                    for f in cf:
                        files[kind_of(f)] += 1
                git(a.work, "rebase", "--abort", agent=a.name)
                # a hurried agent: merge, its own side wins where lines collide
                p2, _ = git(a.work, "merge", "-q", "--no-edit", "-X", "ours", "origin/main", agent=a.name,
                            what="git merge -X ours")
                if p2.returncode != 0:
                    for f in conflicted(a.work):
                        git(a.work, "checkout", "--ours", "--", f)
                    git(a.work, "add", "-A")
                    git(a.work, "commit", "-qm", "merge (ours)")
            p, _ = git(a.work, "push", "-q", "origin", "HEAD:main", agent=a.name, what="git push")
            if p.returncode == 0:
                return
            with LOCK:
                out["pushes rejected (retried)"] += 1
        with LOCK:
            out["syncs given up after 6 tries"] += 1

    for i in range(n):
        wt = f"{top}/clone{i}"
        git(top, "clone", "-q", origin, wt)
        agents.append(Agent(i, wt, None, wt, shared_run, rounds, random.Random(seedn * 100 + i), commit, sync))
    run_agents(agents)
    final = f"{top}/final"
    git(top, "clone", "-q", origin, final)
    lost = 0
    for a in agents:
        got = checkpoint_entries(final, a.run) if a.run else -1
        lost += max(0, a.expected_entries - got)
    out["own-run entries missing on origin"] = lost
    out["shared run entries written"] = 1 + sum(a.shared_entries for a in agents)
    out["shared run entries on origin"] = checkpoint_entries(final, shared_run)
    return out, files, agents, final


def layout_owncommit(n, rounds, top, seedn, machines=2, touch=True):
    """Each machine: one KB clone shared by its writers; every verb commits its own paths;
    a sync (pull by merge, push) under the same lock after every second round."""
    import fcntl
    origin = f"{top}/origin.git"
    seedrepo = f"{top}/seed"
    shared_run = seed(seedrepo, with_code=False)
    git(top, "clone", "-q", "--bare", seedrepo, origin)
    code = f"{top}/code"
    os.makedirs(f"{code}/src")
    git(code, "init", "-q", ".")
    open(f"{code}/src/base.txt", "w").write("base\n")
    git(code, "add", "-A")
    git(code, "commit", "-qm", "code")
    out = collections.Counter()
    files = collections.Counter()
    agents = []
    kbs = []
    for m in range(machines):
        kbdir = f"{top}/kb{m}"
        git(top, "clone", "-q", origin, kbdir)
        kbs.append(kbdir)

    def sync(a, r):
        with open(f"{a.kbdir}/.git/proto.lock", "w") as lk:
            fcntl.flock(lk, fcntl.LOCK_EX)
            for attempt in range(4):
                p, _ = git(a.kbdir, "pull", "--no-rebase", "--no-edit", "-q", agent=a.name, what="proto: git pull (merge)")
                if p.returncode != 0:
                    cf = conflicted(a.kbdir)
                    with LOCK:
                        out["syncs stopped by a conflict"] += 1
                        for f in cf:
                            files[kind_of(f)] += 1
                    for f in cf:
                        git(a.kbdir, "checkout", "--ours", "--", f)
                    git(a.kbdir, "add", "-A")
                    git(a.kbdir, "commit", "-qm", "merge (ours)")
                p, _ = git(a.kbdir, "push", "-q", "origin", "HEAD:main", agent=a.name, what="proto: git push")
                if p.returncode == 0:
                    return
                with LOCK:
                    out["pushes rejected (retried)"] += 1

    for i in range(n):
        wt = f"{top}/code{i}"
        git(code, "worktree", "add", "-q", "-b", f"agent{i}", wt)
        a = Agent(i, wt, kbs[i % machines], wt, shared_run, rounds, random.Random(seedn * 100 + i), None, sync)
        a.own_commit = True
        a.touch = touch
        agents.append(a)
    run_agents(agents)
    owner = {a.run: a.name for a in agents if a.run}
    foreign = total = 0
    for a in agents:
        for paths in a.commits:
            total += 1
            for f in paths:
                m = re.match(r"runs/(run-[^/]+)/", f)
                who = owner.get(m.group(1)) if m else None
                if who and who != a.name:
                    foreign += 1
    out["commits made by verbs"] = total
    out["another writer's own-run files in a verb's commit"] = foreign
    final = f"{top}/final"
    git(top, "clone", "-q", origin, final)
    lost = 0
    for a in agents:
        got = checkpoint_entries(final, a.run) if a.run else -1
        lost += max(0, a.expected_entries - got)
    out["own-run entries missing on origin"] = lost
    out["shared run entries written"] = 1 + sum(a.shared_entries for a in agents)
    out["shared run entries on origin"] = checkpoint_entries(final, shared_run)
    for kbdir in kbs:
        p, _ = git(kbdir, "status", "--short")
        out["files left dirty at the end"] += len(p.stdout.splitlines())
    return out, files, agents, final


def summarize(name, n, out, files, agents, final):
    print(f"\n=== {name}: {n} writers ===")
    verbs = collections.defaultdict(list)
    refused = collections.Counter()
    for r in LOG:
        if r["agent"] is None:
            continue
        verbs[r["what"]].append(r)
        if r["rc"] != 0:
            text = (r["err"] + r["out"]).strip().splitlines()
            msg = text[-1] if text else ""
            msg = re.sub(r"run-[0-9TZ]+-[0-9a-f]+", "RUN", msg)
            msg = re.sub(r"a\d+", "aN", msg)
            msg = re.sub(r"[0-9a-f]{7,40}", "H", msg)
            msg = re.sub(r"/tmp/\S+", "PATH", msg)
            refused[(r["what"], r["rc"], msg[:150])] += 1
    print("verb                              calls  failed  median ms  p90 ms  max ms")
    for what, rows in sorted(verbs.items()):
        ms = sorted(x["ms"] for x in rows)
        bad = sum(1 for x in rows if x["rc"] != 0)
        print(f"{what:33} {len(rows):5} {bad:7} {ms[len(ms)//2]:10.0f} {ms[int(len(ms)*0.9)]:7.0f} {ms[-1]:7.0f}")
    print("failures and refusals:")
    for (what, rc, msg), c in sorted(refused.items(), key=lambda kv: -kv[1]):
        print(f"  {c:4} x [{what}] rc={rc}: {msg}")
    print("counts:")
    for k, v in out.items():
        print(f"  {k}: {v}")
    if files:
        print("Git conflicts by kind of record:")
        for k, v in files.most_common():
            print(f"  {k}: {v}")
    # receipts taken on a dirty subject
    dirty = total = 0
    for dp, _, fs in os.walk(f"{final}/runs"):
        if dp.endswith("/gates"):
            for f in fs:
                try:
                    j = json.load(open(f"{dp}/{f}"))
                except Exception:
                    continue
                total += 1
                dirty += (j.get("subject", {}).get("dirty") or 0) > 0
    print(f"  gate receipts on a dirty subject: {dirty} of {total}")


def main():
    layout, n, rounds = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    seedn = int(sys.argv[4]) if len(sys.argv) > 4 else 1
    top = f"{BASE}/m-{layout}-{n}-{seedn}"
    shutil.rmtree(top, ignore_errors=True)
    os.makedirs(top)
    f = dict(worktrees=layout_worktrees, shared=layout_shared, clones=layout_clones,
             owncommit=layout_owncommit,
             owncommit_apart=lambda *a: layout_owncommit(*a, touch=False))[layout]
    out, files, agents, final = f(n, rounds, top, seedn)
    summarize(layout, n, out, files, agents, final)
    json.dump(LOG, open(f"{top}/log.json", "w"))


if __name__ == "__main__":
    main()

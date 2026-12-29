"""Isolated, writer-created decisions and checks against both public renderings."""
import json
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

TOKENS = [f"⟦cite kind=proposal id=decision/r{i} state=draft⟧" for i in range(1, 7)]
VERBS = ("why", "context", "status")


def more(row, label):
    return [m for m in row["more"] if m["label"] == label]


class Fixture(unittest.TestCase):
    def invoke(self, *args, **env):
        return subprocess.run(args, cwd=self.repo, text=True, capture_output=True, env={
            "HOME": str(self.home), "TMPDIR": str(self.home), "PATH": f"{self.home}/bin:/usr/bin:/bin",
            "GIT_CONFIG_NOSYSTEM": "1", "GIT_AUTHOR_NAME": "ops", "GIT_COMMITTER_NAME": "ops",
            "GIT_AUTHOR_EMAIL": "ops@example.invalid", "GIT_COMMITTER_EMAIL": "ops@example.invalid",
            **env,
        })

    def call(self, *args, exit=0, **env):
        result = self.invoke(*args, **env)
        self.assertEqual(result.returncode, exit, (args, result.stdout[-500:], result.stderr))
        return result.stdout

    def kb(self, *args, **opts):
        return self.call(self.binary, "kb", *args, **opts)

    def commit(self):
        self.call("git", "add", "-A")
        self.call("git", "commit", "--allow-empty", "-qm", "fixture")

    def setUp(self):
        tmp = TemporaryDirectory(prefix="writfold-drift-")
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name)
        self.repo = self.home / "kb"
        self.repo.mkdir()
        self.call("git", "init", "-qb", "main")
        self.kb("init")
        kb_toml = self.repo / ".writfold/kb.toml"
        kb_toml.write_text(kb_toml.read_text() + 'accepted_from = ["operator", "unwitnessed"]\n')
        self.refs = self.repo / "proposals/decision"
        self.refs.mkdir(parents=True)
        for i in range(1, 8):
            self.ref(i, "draft")
        self.commit()

    def ref(self, i, state):
        folder = self.refs / f"r{i}"
        folder.mkdir(exist_ok=True)
        (folder / "proposal.md").write_text(
            f"---\nid: decision/r{i}\nkind: decision\ntitle: Ref {i}\nstatus: {state}\n---\n")

    def accept(self, tokens=TOKENS, title="Probe", *, commit=True):
        out = self.kb("record", "decision", "--title", title, "--target-source", "demo",
                      "--why", "Keep batches small.", "--json")
        row, = json.loads(out)["rows"]
        self.decision, self.path = row["id"], row["path"]
        self.file = self.repo / self.path
        body = self.file.read_text()
        for section, text in {
            "Evidence": "\n".join(tokens),
            "Research": "Read the flush path.", "Alternatives considered": "- shard\n- queue",
            "Acceptance gates": "| id | when | claim | check | by |\n|---|---|---|---|---|\n"
                                "| g1 | applied | unit tests pass | gate:unit | ops |",
        }.items():
            body = body.replace(f"## {section}\n", f"## {section}\n\n{text}\n")
        self.file.write_text(body)
        self.kb("status", self.decision, "--set", "proposed")
        self.kb("status", self.decision, "--set", "accepted", "--by", "ops")
        self.original = self.file.read_text()
        self.pin, = re.findall(r"^accepted_revision: (design-v3:[a-f0-9]{64})$", self.original, re.M)
        self.assertIn("decided_by: ops\n", self.original)
        self.assertTrue(self.original.endswith(": accepted by ops\n"))
        if commit:
            self.commit()

    def read(self, verb, *args, exit=0, **env):
        before = self.file.read_bytes()
        command = (self.binary, "kb", verb, self.decision, *args)
        text = self.invoke(*command, **env)
        self.assertTrue(self.file.read_bytes() == before, f"{verb} rewrote the decision")
        body = self.invoke(*command, "--json", **env)
        self.assertTrue(self.file.read_bytes() == before, f"{verb} --json rewrote the decision")
        self.assertEqual((text.returncode, body.returncode), (exit, exit),
                         (verb, args, text.stdout.splitlines()[-1:], text.stderr, body.stderr))
        return text.stdout, json.loads(body.stdout)

    def result(self, verb, binding="unchanged", reason=None, state="accepted", at=None,
               evidence=None, work=None):
        counts = {}
        if binding != "unchanged":
            counts[f"acceptance_{binding}"] = 1
        partial = reason not in (None, "legacy")
        if evidence:
            for key, name in [("stale", "stale"), ("unknown", "evidence_unknown"),
                              ("unchecked", "unchecked"), ("omitted", "evidence_omitted"),
                              ("cut", "evidence_cut")]:
                if evidence[key]:
                    counts[name] = int(evidence[key])
            partial |= bool(evidence["cut"] or evidence["unknown"] or evidence["unchecked"])
        exit = 2 if partial or binding == "changed" or "stale" in counts else 0
        args = ["--at", at] if at else []
        env = {"WRITFOLD_KB_WORK": str(work)} if work else {}
        text, answer = self.read(verb, *args, exit=exit, **env)
        row, trailer = answer["rows"][0], answer["trailer"]
        self.assertEqual((row["id"], row["status"]), (self.decision, state))
        self.assertIn(f"[{state}]", text)
        self.assertTrue(f"  acceptance: {binding}" in text, f"{verb}: missing acceptance: {binding}")
        acceptance, = more(row, "acceptance")
        self.assertEqual((acceptance["status"], acceptance["path"]), (binding, self.path))
        if reason:
            self.assertEqual(acceptance["reason"], reason)
            self.assertIn(reason, next(line for line in text.splitlines() if "  acceptance:" in line))
        else:
            pin_line = self.original.splitlines().index(f"accepted_revision: {self.pin}") + 1
            self.assertEqual(acceptance["line"], pin_line)
        if binding == "changed":
            self.assertEqual(acceptance["recorded"], self.pin)
            self.assertRegex(acceptance["present"], r"^design-v3:[a-f0-9]{64}$")
            self.assertNotEqual(acceptance["present"], self.pin)
            self.assertIn(self.pin, text)
            self.assertIn(acceptance["present"], text)
        if evidence:
            summary, = more(row, "evidence")
            self.assertEqual(summary["path"], self.path)
            self.assertEqual(summary["basis"], "cached")
            line = next(line for line in text.splitlines() if "  evidence:" in line)
            self.assertIn(f"  evidence: cached {evidence['status']}", line)
            for key, value in evidence.items():
                self.assertEqual(summary[key], value, key)
                if key != "status":
                    word = ("yes" if value else "no") if key == "cut" else value
                    self.assertIn(f"{key}={word}", line.split())
            self.assertIs(summary["cut"], evidence["cut"])
            if summary["cut"]:
                self.assertIsNone(summary["unscanned"])
                self.assertIn("unscanned=unknown", text)
        else:
            self.assertFalse(more(row, "evidence"))
            self.assertNotIn("  evidence:", text)
        coverage = "partial" if partial else "complete"
        self.assertEqual(trailer["coverage"], coverage)
        self.assertIn(f"coverage={coverage}", text)
        self.assertEqual(trailer["counts"], counts)
        for key, count in counts.items():
            self.assertIn(f"{key}={count}", text.splitlines()[-1].split())
        return answer

    def cache_change(self, n=6):
        self.ref(n, "proposed")
        report = self.kb("stale", self.path, exit=2)
        self.assertIn(f"decision/r{n} [changed]", report)
        self.assertIn("checked=6 stale=1", report)

    def checker(self):
        kind = self.repo / ".writfold/sources/src.toml"
        kind.parent.mkdir(parents=True, exist_ok=True)
        kind.write_text('''schema = "writfold-source/1"
kind = "src"
freshness = "checked"
checker = "spy"
fields = ["path"]
required = ["path"]
max_age = "7d"
''')
        spy = self.home / "bin/writfold-check-spy"
        spy.parent.mkdir()
        spy.write_text(f"#!{sys.executable} -I\n" + '''import json, sys
from pathlib import Path
Path(__file__).with_suffix(".ran").touch()
for line in sys.stdin:
    request = json.loads(line)
    if request["op"] == "describe":
        print('{"v":1,"name":"spy","version":"1.0.0","kinds":["src"],"ops":["check"]}', flush=True)
    else:
        print(json.dumps(dict(v=1, id=request["id"], status="fresh", at="r42")), flush=True)
''')
        spy.chmod(0o755)
        return spy.with_suffix(".ran")

    def clone(self):
        self.call("git", "clone", "-q", "--no-local", ".", "../reader")
        self.repo = self.home / "reader"
        self.file = self.repo / self.path
        self.assertEqual(self.file.read_text(), self.original)


def evidence(status, fresh=0, stale=0, unknown=0, unchecked=0, omitted=0, cut=False):
    return dict(status=status, scanned=fresh + stale + unknown + unchecked, fresh=fresh,
                stale=stale, unknown=unknown, unchecked=unchecked, omitted=omitted, cut=cut)

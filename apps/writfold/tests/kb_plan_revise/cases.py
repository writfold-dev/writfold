"""Run: python3 -IB cases.py /path/to/writfold [Revision.test_recorded_failure]."""
import hashlib
import json
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parent))
from fixture import (BY, DESIGN, IMPLEMENT, INVESTIGATE, OPTIONAL, ORIGINAL, REASON, REQUIRED,
                     REVIEW, SAME_CURRENT, STRATEGY, files, proposal, setup)
from evidence import Evidence
from integrity import Integrity
from replay import Replay


def detail(row, label):
    item, = (m for m in row["more"] if m["label"] == label)
    return item


class Revision(Evidence, Integrity, Replay, unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory(prefix="writfold-revise-")
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)

    def route(self, h, pending, *, done=(), stale=False, locked=()):
        status = h.plan("status", "--gates", exit=2 if stale else 0)
        steps = [r for r in status["rows"] if r["kind"] == "step"]
        expected = [(DESIGN, "done"), (OPTIONAL, "skipped")]
        expected.extend((step, "done") for step in done)
        expected.extend((step, "later" if i else "current") for i, step in enumerate(pending))
        self.assertEqual([(r["id"], r["status"]) for r in steps], expected)
        self.assertEqual([r["id"] for r in steps if "locked" in r["flags"]], list(locked))
        self.assertEqual("stale" in steps[0]["flags"], stale)
        self.assertEqual(detail(steps[0], "gate")["status"], "satisfied")
        self.assertIn("moved" if stale else "held", detail(steps[0], "premise")["text"])
        self.assertEqual(status["trailer"]["summary"], "incomplete")
        self.assertEqual(status["trailer"]["counts"]["invalid"], 0)
        return {r["id"]: r for r in steps}

    def receipts(self, h):
        gates = h.kb("gate", "status", "--run", h.run, exit=2)["rows"]
        self.assertEqual({r["id"]: r["status"] for r in gates},
                         {"design": "satisfied", "unit": "failed", "repro": "satisfied"})
        return {r["id"]: r["path"] for r in gates}

    def test_recorded_failure(self):
        """Dev.79 baseline: a genuine failure, not a simulated change of task."""
        h = setup(self.root / "seed")
        receipts = self.receipts(h)
        failed = json.loads((h.store / receipts["unit"]).read_text())
        self.assertEqual(failed["result"]["outcome"], "fail")
        self.assertEqual((h.pair / "calls").read_text().splitlines(), ["design", "unit", "repro"])
        before = files(h.pair)
        steps = self.route(h, ORIGINAL)
        self.assertEqual(detail(steps[IMPLEMENT], "gate")["path"], receipts["unit"])
        h.plan("advance", exit=3)
        h.plan("set", "probe", exit=3)
        self.assertEqual(files(h.pair), before)
        h.move_task()
        reader = h.clone("cold")
        self.route(reader, ORIGINAL, stale=True)
        self.assertEqual(self.receipts(reader), receipts)

    def test_recorded_policy(self):
        """Dev.79 baseline: only the last root is locked, even after a live edit."""
        h = setup(self.root / "seed", required=True)
        self.route(h, ORIGINAL + REQUIRED, locked=REQUIRED[1:])
        self.weaken(h)
        h.plan("repin", "--by", BY, "--reason", "adopt the new lock list")
        self.route(h, ORIGINAL + REQUIRED)

    def weaken(self, h):
        policy = h.store / ".writfold/plans/required.toml"
        policy.write_text(policy.read_text().split("unskippable")[0])
        moved = h.plan("status", exit=2)
        self.assertEqual(moved["trailer"]["policy"], "moved")
        self.assertEqual([r["id"] for r in moved["rows"] if "locked" in r["flags"]],
                         list(REQUIRED[1:]))

    def parent(self, answer):
        token = answer["trailer"].get("parent")
        self.assertIsNotNone(token, "missing trailer.parent")
        self.assertRegex(token, r"^sha256:[a-f0-9]{64}$")
        return token

    def revise(self, h, parent, order, reason=REASON, *, stale=False):
        before = files(h.pair)
        answer = h.kb("plan", "revise", *proposal(h.run, parent, order, reason))
        self.assertEqual(answer["verb"], "plan-revise")
        after = files(h.pair)
        added, = after.keys() - before.keys()
        self.assertEqual({k: v for k, v in after.items() if k != added}, before)
        path = h.pair / added
        self.assertEqual(path.parent, h.plan_dir)
        record = json.loads(path.read_text())
        self.assertEqual(record["schema"], "writfold-plan-revision/1")
        digest = record.pop("digest")
        body = json.dumps(record, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
        self.assertEqual(digest, "sha256:" + hashlib.sha256(body.encode()).hexdigest())
        tip = self.parent(answer)
        self.assertNotEqual(tip, parent)
        self.assertEqual(self.parent(h.plan("status", exit=2 if stale else 0)), tip)
        return tip

    def refused(self, h, parent, order):
        before = files(h.pair)
        h.kb("plan", "revise", *proposal(h.run, parent, order), exit=3)
        self.assertEqual(files(h.pair), before)

    def test_investigate_before_implement(self):
        h = setup(self.root / "seed")
        parent = self.parent(h.plan("status"))
        receipts = self.receipts(h)
        tip = self.revise(h, parent, STRATEGY)
        text = h.plan("status", text=True)
        for value in (BY, REASON, tip):
            self.assertIn(value, text)
        steps = self.route(h, STRATEGY)
        gate = detail(steps[INVESTIGATE], "gate")
        self.assertEqual((gate["status"], gate["path"]), ("satisfied", receipts["repro"]))
        self.assertEqual(self.receipts(h), receipts)
        h.plan("advance")
        steps = self.route(h, (IMPLEMENT, REVIEW), done=(INVESTIGATE,))
        gate = detail(steps[IMPLEMENT], "gate")
        self.assertEqual((gate["status"], gate["path"]), ("failed", receipts["unit"]))
        h.plan("advance", exit=3)
        h.plan("set", "probe", exit=3)

    def test_stale_premise_is_not_a_failed_gate_or_freshened_by_reordering(self):
        h = setup(self.root / "seed")
        parent = self.parent(h.plan("status"))
        h.move_task()
        self.assertEqual(self.parent(h.plan("status", exit=2)), parent)
        self.revise(h, parent, STRATEGY, stale=True)
        self.route(h, STRATEGY, stale=True)
        self.receipts(h)

    def test_usage_requires_every_coordinate_even_with_a_current_run(self):
        h = setup(self.root / "seed")
        args = proposal(h.run, self.parent(h.plan("status")), STRATEGY)
        self.assertTrue((h.store / ".git/writfold/current-run").exists())
        before = files(h.pair)
        for flag in ("--run", "--parent", "--by", "--reason", "--step"):
            with self.subTest(missing=flag):
                index = args.index(flag)
                rest = args[index + 2:] if flag != "--step" else []
                h.kb("plan", "revise", *args[:index], *rest, exit=1)
                self.assertEqual(files(h.pair), before)

    def test_complete_permutation_of_open_paths_only(self):
        h = setup(self.root / "seed")
        parent = self.parent(h.plan("status"))
        for order in (ORIGINAL, STRATEGY[:-1], STRATEGY + (REVIEW,),
                      (INVESTIGATE, IMPLEMENT, INVESTIGATE), (INVESTIGATE, IMPLEMENT, "change#1/new"),
                      (DESIGN,) + STRATEGY, (OPTIONAL,) + STRATEGY):
            with self.subTest(order=order):
                self.refused(h, parent, order)
        self.route(h, ORIGINAL)

    def test_same_current_does_not_mean_same_parent(self):
        h = setup(self.root / "seed")
        parent = self.parent(h.plan("status"))
        tip = self.revise(h, parent, SAME_CURRENT, "Review before investigating")
        self.refused(h, parent, STRATEGY)
        self.route(h, SAME_CURRENT)
        h.kb("plan", "revise", *proposal(h.run, tip, STRATEGY), text=True)
        self.route(h, STRATEGY)

    def test_locked_slots_root_boundaries_and_policy_cut(self):
        h = setup(self.root / "seed", required=True)
        parent = self.parent(h.plan("status"))
        notes, check, publish = REQUIRED
        self.refused(h, parent, ORIGINAL + (notes, publish, check))
        self.refused(h, parent, (IMPLEMENT, INVESTIGATE, notes, REVIEW, check, publish))
        self.refused(h, parent, STRATEGY)
        tip = self.revise(h, parent, STRATEGY + REQUIRED)
        self.route(h, STRATEGY + REQUIRED, locked=(check, publish))
        self.weaken(h)
        self.refused(h, tip, ORIGINAL + REQUIRED)
        h.plan("repin", "--by", BY, "--reason", "adopt the new lock list")
        self.route(h, STRATEGY + REQUIRED)
        fresh = self.parent(h.plan("status"))
        self.assertNotEqual(fresh, tip)
        self.refused(h, tip, ORIGINAL + REQUIRED)
        self.revise(h, fresh, ORIGINAL + REQUIRED)

    def test_weaker_gate_definition_requires_explicit_repin(self):
        h = setup(self.root / "seed")
        unit = h.pair / "service/.writfold/gates/unit.toml"
        unit.write_text(unit.read_text().replace("grep -qx fixed src/app", "true"))
        moved = h.plan("status", exit=2)
        self.assertEqual(moved["trailer"]["policy"], "moved")
        self.refused(h, self.parent(moved), STRATEGY)

    def test_static_include_and_loop_cannot_be_revised(self):
        for name, review in (("include", "review: use=probe"), ("loop", "review: unit loop=probe max=2")):
            with self.subTest(name=name):
                h = setup(self.root / name, review=review)
                tail = (REVIEW + "/probe#1/trace", REVIEW)
                self.route(h, (IMPLEMENT, INVESTIGATE) + tail)
                self.refused(h, self.parent(h.plan("status")), (INVESTIGATE, IMPLEMENT) + tail)


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("run without -O so fixture assertions are checked")
    unittest.main(argv=[sys.argv[0], *sys.argv[2:]])

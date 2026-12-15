"""Run: python3 -IB cases.py /path/to/writfold [Exits.test_recorded_history]."""
import sys
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parent))
from fixture import BINARY, LAST, LOOP, PREMISES, URL, call, clone, files, git, kb
from history import History, read
from ambiguity import Ambiguities


class Exits(Ambiguities, unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        tmp = TemporaryDirectory(prefix="writfold-exits-")
        cls.addClassCleanup(tmp.cleanup)
        cls.root = Path(tmp.name)
        seed = cls.root / "seed"
        cls.history = History(seed)
        cls.before = files(seed)
        cls.readers = [clone(seed, cls.root / name) for name in ("one", "two")]
        cls.snapshots = [files(pair) for pair in cls.readers]

    def tearDown(self):
        self.assertEqual(files(self.root / "seed"), self.before)
        for pair, before in zip(self.readers, self.snapshots):
            self.assertEqual(files(pair), before)
            self.assertFalse((pair / "kb/.git/writfold/current-run").exists())
            for name in ("service", "kb"):
                self.assertFalse(git(pair / name, "status", "--porcelain"))
        calls = (self.root / "calls").read_text().splitlines()
        self.assertEqual(calls, ["guard", "fixed", "fixed", "fixed", "fixed", "guard", "fixed"])

    def test_recorded_history(self):
        """Baseline independent of the new bindings and verb (also run on dev.79)."""
        h = self.history
        self.assertEqual([h.events[n]["ordinal"] for n in (2, 3, 4)], [2, 4, 5])
        detour = read(h.store / h.plan / "splice-fix.1~converge~other.3.json")
        self.assertEqual((detour["parent"], detour["ordinal"]), (LOOP, 3))
        for rank in (2, 3, 4, 5):
            self.assertEqual(h.item(rank)["evidence"], h.item(2)["evidence"])
            self.assertEqual(h.item(rank)["standing"], "failed")
        self.assertEqual(h.events[4]["template"]["digest"], h.events[5]["template"]["digest"])
        self.assertNotEqual(h.events[4]["includes"][0]["digest"], h.events[5]["includes"][0]["digest"])
        first, dirty, checker, moved, retry = [h.receipt(n) for n in (5, 6, 7, 8, 9)]
        self.assertEqual(first["subject"]["commit"], dirty["subject"]["commit"])
        self.assertNotEqual(first["subject"]["scope"], dirty["subject"]["scope"])
        self.assertEqual(first["definition"], dirty["definition"])
        self.assertNotEqual(dirty["definition"]["digest"], checker["definition"]["digest"])
        self.assertEqual(dirty["subject"], checker["subject"])
        self.assertEqual([p["record"] for p in checker["premises"]], sorted(PREMISES))
        self.assertNotEqual(checker["premises"][0]["blob"], moved["premises"][0]["blob"])
        self.assertEqual(moved["premises"], retry["premises"])
        self.assertEqual((moved["result"]["outcome"], retry["result"]["outcome"]), ("fail", "pass"))
        self.assertEqual(h.item(6, "guard")["standing"], "stale")
        self.assertEqual(h.item(9)["standing"], "satisfied")
        self.assertEqual(h.item(9, "guard")["standing"], "failed")
        self.assertEqual(read(h.store / h.item(6)["evidence"]), first)
        for pair in self.readers:
            status = kb(pair, "gate", "status", "--run", h.run, exit=2)
            self.assertEqual(status["trailer"]["counts"]["invalid"], 0)
            plan = kb(pair, "plan", "status", "--run", h.run, "--budget-tokens", "50000")
            self.assertEqual(plan["trailer"]["policy"], "same")
            self.assertEqual(plan["trailer"]["counts"]["repinned"], 1)
            step, = (r for r in plan["rows"] if r["id"] == LOOP)
            self.assertEqual((step["loop"]["rounds"], step["loop"]["exit"]), (LAST, "spent"))
            self.assertIn("spent", step["flags"])
            self.assertNotIn("next", [m["label"] for m in step["more"]])
            self.assertFalse((pair / "kb" / h.splice(LAST + 1)).exists())

    def test_receipts_bind_the_declared_repository(self):
        h = self.history
        key = h.receipt(2)["subject"].get("repository_key")
        self.assertIsInstance(key, str)
        self.assertTrue(key)
        self.assertNotIn(URL, key)
        self.assertNotIn(str(self.root), key)
        for receipt in h.receipts.values():
            self.assertEqual(receipt["subject"]["repository_key"], key)

    def test_witness_binds_the_selected_receipt_and_exit_order(self):
        h = self.history
        for rank in range(2, LAST + 1):
            for gate in ("guard", "fixed"):
                item, receipt = h.item(rank, gate), h.receipt(rank, gate)
                if rank == 10 or item["standing"] == "stale":
                    self.assertNotIn("witness", item, (rank, gate))
                    continue
                order = PREMISES if rank < 4 else PREMISES[::-1]
                self.assertIn("witness", item, (rank, gate, item))
                self.assertEqual(item["witness"], {
                    "receipt": receipt["digest"],
                    "repository_key": receipt["subject"]["repository_key"],
                    "definition": receipt["definition"]["digest"],
                    "scope": ["src/**"], "premises": order if gate == "fixed" else [],
                }, (rank, gate))

    def compare(self, rank, *, gate="fixed", case="original", exit=0):
        h = self.history
        rows = []
        for pair in self.readers:
            result = kb(pair, "plan", "compare", LOOP, "--gate", gate, "--round", str(rank),
                        "--run", h.run, "--at", h.at[case], exit=exit)
            self.assertEqual(result["verb"], "plan-compare")
            row, = result["rows"]
            self.assertEqual((row["run"], row["id"], row["gate"]), (h.run, LOOP, gate))
            rows.append(row)
        self.assertEqual(*rows)
        return rows[0]

    def source(self, actual, rank, gate="fixed", *, reason=None, alias=False):
        h = self.history
        exists = rank <= LAST
        self.assertEqual(actual["round"], rank)
        self.assertEqual(actual["splice"], h.splice(rank) if exists else None)
        path = h.item(rank, gate)["evidence"] if exists else None
        self.assertEqual(actual["evidence"], h.alias if alias else path)
        pin = h.receipt(rank, gate)["digest"] if exists and reason != "witness-missing" else None
        self.assertEqual(actual["pin"], pin)
        self.assertEqual(actual["reason"], reason)

    def deltas(self, row, reused, subject, inputs, definition, outcome):
        self.assertIs(row["reused"], reused)
        self.assertEqual((row["subject"], row["inputs"], row["definition"], row["outcome"]),
                         (subject, inputs, definition, outcome))

    def test_compare_requires_explicit_coordinates_and_a_resolvable_commit(self):
        h = self.history
        command = ("plan", "compare", LOOP)
        args = ["--gate", "fixed", "--round", "3", "--run", h.run, "--at", h.at["original"]]
        for index in range(0, len(args), 2):
            with self.subTest(missing=args[index]):
                kb(self.readers[0], *command, *args[:index], *args[index + 2:], exit=1)
        kb(self.readers[0], *command, *args[:-1], "0" * 40, exit=3)

    def test_adjacent_body_starts_not_ordinals_or_invocations(self):
        for rank, gate, reused, subject, inputs, definition, outcome in [
            (3, "fixed", True, "same", "same", "same", "same"),
            (3, "guard", True, "same", "same", "same", "same"),  # known zero
            (4, "fixed", True, "same", "changed", "same", "same"),
            (6, "fixed", False, "changed", "same", "same", "same"),
            (7, "fixed", False, "same", "same", "changed", "unknown"),
            (8, "fixed", False, "same", "changed", "same", "same"),
            (9, "fixed", False, "same", "same", "same", "changed"),
        ]:
            with self.subTest(rank=rank, gate=gate):
                partial = outcome == "unknown"
                row = self.compare(rank, gate=gate, exit=2 if partial else 0)
                self.source(row["prior"], rank - 1, gate)
                self.source(row["current"], rank, gate)
                self.deltas(row, reused, subject, inputs, definition, outcome)
                if partial:
                    self.assertTrue(row["reason"])
                else:
                    self.assertIsNone(row["reason"])

    def test_one_indivisible_comparison_with_both_recorded_answers(self):
        pair = self.readers[0]
        h = self.history
        args = ("plan", "compare", LOOP, "--gate", "fixed", "--round", "9",
                "--run", h.run, "--at", h.at["original"])
        small = kb(pair, *args, "--budget-tokens", "1")
        self.assertEqual(small["rows"], [])
        self.assertEqual(small["trailer"]["omitted"], 1)
        budget = str(small["trailer"]["needs"])
        row, = kb(pair, *args, "--budget-tokens", budget)["rows"]
        self.assertEqual((row["prior"]["outcome"], row["current"]["outcome"]), ("fail", "pass"))
        text = call(pair / "service", BINARY, "kb", *args, "--budget-tokens", budget,
                    WRITFOLD_KB=str(pair / "kb"))
        for value in ("distinct filings", "outcome=changed", "round 8 outcome=fail",
                      "round 9 outcome=pass", h.splice(8), h.splice(9),
                      h.receipt(8)["digest"], h.receipt(9)["digest"]):
            self.assertIn(value, text)

    def test_unbound_is_not_a_pair(self):
        for rank, gate, case, reason in [
            (5, "fixed", "original", None),  # only the nested include moved
            (6, "fixed", "missing", "receipt-missing"),
            (6, "fixed", "replaced", "receipt-pin"),
            (6, "fixed", "alias", "reference-invalid"),
            (6, "fixed", "mixed", "witness-missing"),
            (6, "fixed", "legacy", "witness-missing"),
            (6, "guard", "original", "witness-missing"),  # stale fallback
            (10, "fixed", "original", "witness-missing"),  # wrong remote
            (LAST + 1, "fixed", "original", "round-missing"),
        ]:
            with self.subTest(rank=rank, gate=gate, case=case):
                row = self.compare(rank, gate=gate, case=case, exit=2)
                self.source(row["prior"], rank - 1, gate)
                self.source(row["current"], rank, gate, reason=reason, alias=case == "alias")
                self.deltas(row, None, "unknown", "unknown", "unknown", "unknown")
                if rank == 5:
                    self.assertEqual(row["reason"], "context-changed")
                else:
                    self.assertTrue(row["reason"])

    def test_missing_retained_evidence_invalidates_both_uses(self):
        row = self.compare(3, gate="guard", case="retained-missing", exit=2)
        for side, rank in (("prior", 2), ("current", 3)):
            reason = row[side]["reason"]
            self.assertTrue(reason)
            self.source(row[side], rank, "guard", reason=reason)
        self.deltas(row, None, "unknown", "unknown", "unknown", "unknown")

    def test_no_skipping_a_missing_prior_or_synthesizing_a_later_exit(self):
        row = self.compare(7, case="missing", exit=2)
        self.source(row["prior"], 6, reason="receipt-missing")
        self.source(row["current"], 7)
        self.deltas(row, None, "unknown", "unknown", "unknown", "unknown")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("run without -O so fixture assertions are checked")
    unittest.main(argv=[sys.argv[0], *sys.argv[2:]])

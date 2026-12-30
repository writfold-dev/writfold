"""Run directly: python3 -IB cases.py /path/to/writfold [Drift.test_name]."""
from contextlib import closing
import json
from pathlib import Path
import re
import sqlite3
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from fixture import Fixture, TOKENS, VERBS, evidence, more


class Drift(Fixture):
    def test_bookkeeping_is_not_material_or_positive_evidence(self):
        self.accept([], commit=False)
        edited = re.sub(r"updated: .*", "updated: 2001-01-01", self.original)
        edited = edited.replace("decided_by: ops", "decided_by: team") + "- Corrected owner.\n"
        for state, body in [("accepted", self.original), ("accepted", edited),
                            ("applied", edited), ("verified", edited), ("landing", edited)]:
            self.file.write_text(body.replace("status: accepted", f"status: {state}"))
            with self.subTest(state=state, edited=body != self.original):
                self.result("why", state=state, evidence=evidence("none"))

    def test_material_changes_even_when_every_check_is_fresh(self):
        self.accept()
        self.kb("stale", self.path)
        for match in ["title: Probe", "target_source: demo", "Keep batches small."]:
            self.file.write_text(self.original.replace(match, match + "x"))
            for verb in VERBS:
                with self.subTest(verb=verb, field=match):
                    summary = None if verb == "status" else evidence(
                        "fresh", fresh=6, omitted=1 if verb == "why" else 6)
                    body = self.result(verb, "changed", evidence=summary)
                    if verb == "why" and match.startswith("Keep"):
                        self.assertEqual(more(body["rows"][0], "why")[0]["text"], match + "x")

    def test_unavailable_is_not_changed_or_silently_legacy(self):
        self.accept([])
        absent = self.original.replace(f"accepted_revision: {self.pin}\n", "")
        for reason, body in [
            ("legacy", absent.replace("workflow_version: 3\n", "")),
            ("legacy", absent.replace("workflow_version: 3", "workflow_version: 2")),
            ("missing", absent), ("invalid", self.original.replace(self.pin, "")),
            ("invalid", self.original.replace(self.pin, "design-v3:" + "A" * 64)),
            ("invalid", self.original.replace(self.pin, self.pin[10:])),
            ("unsupported", self.original.replace("workflow_version: 3", "workflow_version: 9")),
        ]:
            self.file.write_text(body)
            for verb in VERBS:
                with self.subTest(verb=verb, reason=reason):
                    self.result(verb, "unavailable", reason,
                                evidence=None if verb == "status" else evidence("none"))

    def test_six_fresh_and_replacing_only_the_sixth_token(self):
        self.accept()
        self.kb("stale", self.path)
        with self.subTest(case="six fresh"):
            self.result("why", evidence=evidence("fresh", fresh=6, omitted=1))
        self.file.write_text(self.original.replace("decision/r6", "decision/r7"))
        self.result("why", "changed", evidence=evidence("unknown", fresh=5, unchecked=1, omitted=1))

    def test_unchanged_with_only_five_observations(self):
        self.accept()
        self.file.write_text(self.original.replace(TOKENS[-1], ""))
        self.assertIn("checked=5 stale=0", self.kb("stale", self.path))
        self.file.write_text(self.original)
        self.result("why", evidence=evidence("unknown", fresh=5, unchecked=1, omitted=1))

    def test_witness_beside_a_miss_and_changed_material(self):
        self.accept()
        self.cache_change()
        self.file.write_text(self.original.replace("decision/r1", "decision/r7"))
        self.result("why", "changed", evidence=evidence("stale", fresh=4, stale=1,
                                                        unchecked=1, omitted=1))

    def test_stale_sixth_rebuild_and_empty_clone(self):
        self.accept()
        self.cache_change()
        self.commit()  # The cold reader gets identical inputs, including r6's proposal.
        for rebuild in (False, True):
            if rebuild:
                self.kb("index", "rebuild")
            for verb in VERBS:
                with self.subTest(verb=verb, rebuild=rebuild):
                    summary = None if verb == "status" else evidence(
                        "stale", fresh=5, stale=1, omitted=1 if verb == "why" else 5)
                    answer = self.result(verb, evidence=summary)
                    if verb == "why":
                        row, = answer["rows"]
                        details = more(row, "cite")
                        self.assertEqual(len(details), 5)
                        self.assertTrue(all("[fresh]" in item["text"] for item in details))
                        line = self.original.splitlines().index(TOKENS[-1]) + 1
                        self.assertTrue(any(m["line"] == line and m["path"] == self.path
                                            and "writfold kb stale " in m["text"] and self.path in m["text"]
                                            for m in more(row, "next")))
                        self.assertEqual(answer["trailer"]["omitted"], 0)
        self.assertIn("decision/r6 [changed]", self.kb("stale", self.path, exit=2))
        self.clone()
        self.result("why", evidence=evidence("unknown", unchecked=6, omitted=1))

    def test_malformed_sixth_is_unknown_not_stale(self):
        self.accept(TOKENS[:5] + ["⟦cite kind=web"])
        self.assertIn("unverifiable=1", self.kb("stale", self.path, exit=2))
        for verb, omitted in (("why", 1), ("context", 5)):
            with self.subTest(verb=verb):
                self.result(verb, evidence=evidence("unknown", fresh=5, unknown=1, omitted=omitted))

    def test_six_stale_are_not_five_context_rows(self):
        self.accept([TOKENS[0]] * 6)
        self.ref(1, "proposed")
        self.assertIn("checked=6 stale=6", self.kb("stale", self.path, exit=2))
        answer = self.result("context", evidence=evidence("stale", stale=6, omitted=1))
        self.assertEqual(len([row for row in answer["rows"] if row["kind"] == "cite"]), 5)

    def test_no_fit_exact_fit_and_cursor_recovery(self):
        self.accept()
        self.cache_change()
        with self.subTest(verb="why"):
            low, page = self.read("why", "--budget-tokens", "1", exit=2)
            self.assertEqual(page["rows"], [])
            self.assertEqual(page["trailer"]["omitted"], 1)
            self.assertEqual(page["trailer"]["counts"], {"stale": 1, "evidence_omitted": 1})
            self.assertIn("evidence_omitted=1", low.splitlines()[-1])
        text, empty = self.read("context", "--budget-tokens", "1", exit=2)
        trailer = empty["trailer"]
        self.assertEqual(empty["rows"], [])
        self.assertEqual(trailer["omitted"], 2)
        self.assertIsNone(trailer["cursor"])
        self.assertIn(self.path, text)
        self.assertTrue(any(self.path in note for note in empty["notes"]))
        budget = ["--budget-tokens", str(trailer["needs"])]
        text, first = self.read("context", *budget, exit=2)
        self.assertIn("  evidence: cached stale", text)
        self.assertNotIn("\ncite ", text)
        primary, = first["rows"]
        self.assertEqual(more(primary, "evidence")[0]["status"], "stale")
        self.assertEqual(first["trailer"]["omitted"], 1)
        _, second = self.read("context", *budget, "--cursor", first["trailer"]["cursor"], exit=2)
        detail, = second["rows"]
        self.assertEqual(detail["id"], "proposal:decision/r6")
        for page in (empty, first, second):
            self.assertEqual(page["trailer"]["counts"], {"stale": 1, "evidence_omitted": 5})

    def test_work_counts_raw_rows_and_preserves_a_stale_prefix(self):
        self.accept(["⟦cite illus kind=web⟧"] + TOKENS)
        self.kb("stale", self.path)
        with self.subTest(case="one extra raw row"):
            self.result("why", work=6, evidence=evidence("unknown", fresh=5, cut=True))
        with self.subTest(case="exact fit"):
            self.result("why", work=7, evidence=evidence("fresh", fresh=6, omitted=1))
        self.cache_change(1)
        self.result("why", work=6, evidence=evidence("stale", fresh=4, stale=1, cut=True))

    def test_two_answers_share_work_but_not_their_evidence(self):
        self.accept(TOKENS[:2], "Probe Alpha")
        self.accept(TOKENS[:2], "Probe Beta")
        self.kb("stale")
        for work, scanned in [(1, [1, 0]), (3, [2, 1])]:
            with self.subTest(work=work):
                body = self.kb("why", "Probe", "--json", WRITFOLD_KB_WORK=str(work), exit=2)
                rows = json.loads(body)["rows"]
                summaries = [more(row, "evidence")[0] for row in rows]
                self.assertEqual([e["scanned"] for e in summaries], scanned)
                self.assertEqual([e["cut"] for e in summaries], [work == 1, True])
                if work == 1:
                    self.assertEqual(more(rows[1], "acceptance")[0]["reason"], "limit")

    def test_legacy_can_still_have_stale_evidence(self):
        self.accept()
        self.cache_change()
        legacy = self.original.replace(f"accepted_revision: {self.pin}\n", "")
        self.file.write_text(legacy.replace("workflow_version: 3\n", ""))
        self.result("why", "unavailable", "legacy", evidence=evidence("stale", fresh=5,
                                                                    stale=1, omitted=1))

    def test_snapshot_faults_are_not_comparisons(self):
        self.accept([])
        self.kb("index", "rebuild")
        index, = (self.repo / ".git/writfold").glob("kb-index-*.sqlite")
        with closing(sqlite3.connect(index)) as db:
            db.execute("UPDATE files SET sha256=zeroblob(32) WHERE path=?", (self.path,))
            self.assertEqual(db.total_changes, 1)
            db.commit()
        with self.subTest(case="mismatched snapshot"):
            self.result("why", "unavailable", "unreadable", evidence=evidence("unknown", cut=True))
        self.kb("index", "rebuild")
        dup = self.file.parent.with_suffix(".md")
        dup.write_text(self.original)
        saved_path = self.path
        self.path = str(dup.relative_to(self.repo))
        with self.subTest(case="second claimant"):
            self.result("why", "unavailable", "unreadable", evidence=evidence("unknown", cut=True))
        self.path = saved_path
        dup.unlink()
        self.file.write_text(self.original + " " * (4 * 1024 * 1024))
        self.result("why", "unavailable", "limit", evidence=evidence("unknown", cut=True))

    def test_duplicate_pin_cannot_resolve_a_primary(self):
        self.accept([])
        self.file.write_text(self.original.replace(self.pin, f"{self.pin}\naccepted_revision: bad"))
        text, answer = self.read("why", exit=2)
        self.assertEqual(answer["trailer"]["answer"], "unknown")
        self.assertNotIn("  acceptance:", text)

    def test_recorded_fresh_is_not_a_stale_flag_or_an_excuse_to_run_the_checker(self):
        ran = self.checker()
        self.accept(["⟦cite kind=src path=lib.c⟧"])
        self.assertFalse(ran.exists())
        self.assertIn("recorded-now=1", self.kb("stale", "--record"))
        self.assertTrue(ran.exists())
        ran.unlink()
        self.commit()
        self.clone()
        for verb in VERBS:
            with self.subTest(verb=verb):
                summary = None if verb == "status" else evidence("fresh", fresh=1,
                                                                 omitted=int(verb == "context"))
                body = self.result(verb, evidence=summary)
                if verb == "why":
                    detail, = more(body["rows"][0], "cite")
                    self.assertIn("recorded", detail["flags"])
        self.assertFalse(ran.exists())

    def test_at_is_bound_to_the_tree_not_the_present_file_or_cache(self):
        self.accept()
        changed = self.original.replace("title: Probe", "title: Revised")
        self.file.write_text(changed)
        self.commit()
        self.cache_change()
        for at, binding, today in [("HEAD~1", "unchanged", changed), ("HEAD", "changed", self.original)]:
            self.file.write_text(today)
            for verb in VERBS:
                with self.subTest(verb=verb, at=at):
                    answer = self.result(verb, binding, at=at)
                    self.assertEqual(answer["trailer"]["index"], "at")
                    self.assertNotIn(f"writfold kb stale {self.path}", str(answer))
                    self.assertNotIn("[fresh]", str(answer))
                    self.assertNotIn("[changed]", str(answer))
                    if verb == "why":
                        citations = more(answer["rows"][0], "cite")
                        self.assertEqual(len(citations), 5)
                        self.assertTrue(all("[unchecked]" in m["text"] for m in citations))


if __name__ == "__main__":
    Drift.binary = Path(sys.argv.pop(1)).resolve()
    unittest.main()

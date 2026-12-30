"""Run directly with python3 -I kb_disputes.py /path/to/writfold."""
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest


BINARY = Path(sys.argv.pop(1)).resolve()
BATCH = "proposal/decision/batch"
SINGLE = "proposal/decision/single"
REL = "inventory/relationships"
FORBIDDEN = set(r'/\:*?"<>|%')


def encode_part(text, first=False):
    raw = text.encode("utf-8")
    out = []
    for i, b in enumerate(raw):
        c = chr(b) if b < 128 else ""
        adj_us = b == ord("_") and (
            i == 0 or i + 1 == len(raw)
            or (i > 0 and raw[i - 1] == ord("_"))
            or (i + 1 < len(raw) and raw[i + 1] == ord("_"))
        )
        lead_dot = first and i == 0 and b == ord(".")
        if b < 0x20 or b >= 0x7F or c in FORBIDDEN or adj_us or lead_dot:
            out.append(f"%{b:02X}")
        else:
            out.append(c)
    return "".join(out)


def canonical_stem(ty, src, dst):
    return f"{encode_part(ty, True)}__{encode_part(src)}__{encode_part(dst)}"


def document(name):
    return f"proposals/decision/{name}/proposal.md"


class Disputes(unittest.TestCase):
    def setUp(self):
        home = TemporaryDirectory()
        self.addCleanup(home.cleanup)
        self.repo = Path(home.name) / "kb"
        (self.repo / REL).mkdir(parents=True)
        # Git needs a tracked asset for the old tree to be a KB too.
        (self.repo / "inventory/assets").mkdir()
        (self.repo / "inventory/assets/ledger.json").write_text('{"id":"ledger","kind":"service"}')
        self.git("init", "-qb", "main")
        self.decision("batch")
        self.decision("single")

    def call(self, *args, exit=0, work=100000):
        result = subprocess.run(args, cwd=self.repo, capture_output=True, text=True, env={
            "PATH": "/usr/bin:/bin", "HOME": str(self.repo.parent), "GIT_CONFIG_NOSYSTEM": "1",
            "GIT_AUTHOR_NAME": "test", "GIT_AUTHOR_EMAIL": "test@example.invalid",
            "GIT_COMMITTER_NAME": "test", "GIT_COMMITTER_EMAIL": "test@example.invalid",
            "WRITFOLD_KB_WORK": str(work),
        })
        self.assertEqual(result.returncode, exit, result)
        return result.stdout

    def git(self, *args):
        return self.call("git", *args).strip()

    def commit(self):
        self.git("add", "-A")
        self.git("commit", "-qm", "decisions")

    def decision(self, name, fields="", evidence=""):
        path = self.repo / document(name)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(f"---\nid: decision/{name}\nkind: decision\ntitle: {name}\n"
                        f"status: accepted\naccepted_author: operator/typed\ntarget_source: ledger\n{fields}---\n\n"
                        f"## Why\n\nUse {name} writes.\n{evidence}")

    def link(self, status="explicit", **fields):
        record = {"type": "disputes", "from": BATCH, "to": SINGLE, **fields}
        if status is not None:
            record["status"] = status
        stem = canonical_stem(record["type"], record["from"], record["to"])
        path = self.repo / REL / f"{stem}.json"
        path.write_text(json.dumps(record) + "\n")
        return path, stem

    def read(self, *args, exit=2, work=100000):
        return json.loads(self.call(BINARY, "kb", *args, "--json", exit=exit, work=work))

    def counts(self, answer, coverage, **expected):
        trailer = answer["trailer"]
        self.assertEqual(trailer["coverage"], coverage, answer)
        actual = {k: v for k, v in trailer["counts"].items() if k.startswith("conflict") and v}
        self.assertEqual(actual, expected, answer)

    def notices(self, answer, primary, expected):
        row, = [r for r in answer["rows"] if r["kind"] == "decision"]
        self.assertEqual((row["id"], row["status"]), (primary, "accepted"), answer)
        notices = [m for m in row["more"] if m["label"] == "conflict"]
        self.assertEqual([(m["path"], m["line"], m["status"]) for m in notices],
                         [(f"{REL}/{stem}.json", 1, status) for stem, status in expected], answer)
        return notices

    def test_one_body_in_either_direction_even_with_filtered_neighbours(self):
        _, pair = self.link(applicability="")
        self.commit()
        for primary, other, direction in [(BATCH, SINGLE, r"\b(out|outgoing|to)\b|->|→"),
                                          (SINGLE, BATCH, r"\b(in|incoming|from)\b|<-|←")]:
            blob = self.git("rev-parse", "HEAD:" + document(other.split("/")[-1]))
            for cmd in [("why", primary), ("context", primary, "--rel", "mentions")]:
                with self.subTest(cmd=cmd):
                    answer = self.read(*cmd)
                    self.counts(answer, "complete", conflicts=1)
                    notice, = self.notices(answer, primary, [(pair, "declared")])
                    detail = json.dumps(notice, ensure_ascii=False)
                    for value in [other, blob[:12], "authored", "explicit"]:
                        self.assertIn(value, detail)
                    if "from" in notice and "to" in notice:
                        self.assertEqual((notice["from"], notice["to"]), (BATCH, SINGLE))
                    else:
                        self.assertRegex(detail, direction)
                    text = self.call(BINARY, "kb", *cmd, exit=2)
                    for value in [primary, other, "declared", f"{REL}/{pair}.json:1", "conflicts=1"]:
                        self.assertIn(value, text)

    def test_no_parser_default_is_an_authored_status(self):
        for name in ["a1", "a2", "a3"]:
            self.decision(name)
        _, s1 = self.link(None, to="proposal/decision/a1")
        _, s2 = self.link("disputed", to="proposal/decision/a2")
        _, s3 = self.link("tentative", to="proposal/decision/a3")
        self.commit()
        answer = self.read("why", BATCH)
        self.counts(answer, "partial", conflict_unknown=3)
        missing, disputed, other = self.notices(
            answer, BATCH, [(s1, "unknown"), (s2, "unknown"), (s3, "unknown")])
        self.assertNotIn("explicit", json.dumps(missing))
        self.assertIn("disputed", json.dumps(disputed))
        self.assertIn("tentative", json.dumps(other))

    def test_duplicate_status_never_takes_the_last_value(self):
        for key in ["status", r"stat\u0075s"]:
            with self.subTest(key=key):
                path, _ = self.link("retired")
                raw = path.read_text().removesuffix("}\n")
                path.write_text(raw + f',"{key}":"explicit"}}\n')
                self.commit()
                answer = self.read("why", BATCH)
                self.assertEqual(answer["trailer"]["coverage"], "partial", answer)
                counts = answer["trailer"]["counts"]
                self.assertFalse(counts.get("conflicts"), answer)
                self.assertTrue(counts.get("conflict_unknown") or counts.get("conflict_cut"), answer)

    def test_inference_is_only_diagnostic_and_retired_is_out(self):
        self.decision("old-target")
        _, guess = self.link("inferred")
        self.link("retired", **{"from": "proposal/decision/old-target"})
        self.link("disputed", type="mentions")
        self.commit()
        answer = self.read("why", SINGLE, exit=0)
        self.counts(answer, "complete", conflict_inferred=1)
        self.notices(answer, SINGLE, [(guess, "inferred")])

    def test_unknown_scope_and_unresolved_destination_are_not_distinct_versions(self):
        self.decision("batch", "target_revision: v1\n")
        self.decision("single", "target_revision: v1\n")
        self.decision("mixed")
        self.decision("later", "target_revision: v2\n")
        _, cond = self.link(applicability="all")
        stems = {}
        for name in ["absent", "mixed", "later"]:
            _, stems[name] = self.link(to=f"proposal/decision/{name}")
        self.commit()
        answer = self.read("why", BATCH)
        self.counts(answer, "partial", conflict_unknown=3)
        expected = sorted([(stems["absent"], "unknown"), (stems["mixed"], "unknown"), (cond, "unknown")])
        absent, *_ = self.notices(answer, BATCH, expected)
        self.assertIn("proposal/decision/absent", json.dumps(absent))

    def test_six_sources_and_a_witness_before_a_work_cut(self):
        stems = []
        for n in range(6):
            self.decision(f"target{n}")
            _, stem = self.link("confirmed", to=f"proposal/decision/target{n}")
            stems.append(stem)
        self.commit()
        # The same five notices fit; only the complete scan knows the sixth was declared.
        for work, remainder in [(5, {"conflict_cut": 1}), (6, {"conflict_omitted": 1})]:
            with self.subTest(work=work):
                answer = self.read("why", BATCH, work=work)
                self.counts(answer, "partial", conflicts=work, **remainder)
                self.notices(answer, BATCH, [(s, "declared") for s in stems[:5]])

    def test_replacement_does_not_inherit_a_dispute_and_a_broken_chain_is_unknown(self):
        _, old_stem = self.link()
        self.decision("next")
        old = self.repo / document("single")
        original = old.read_text().replace("status: accepted", "status: superseded")
        for successor in ["decision/next", "decision/gone", "decision/single"]:
            with self.subTest(successor=successor):
                old.write_text(original.replace(
                    "status: superseded", f"status: superseded\nsuperseded_by: {successor}"))
                self.commit()
                if successor == "decision/next":
                    self.counts(self.read("why", BATCH, exit=0), "complete")
                    redirected = self.read("why", SINGLE, exit=0)
                    self.counts(redirected, "complete")
                    self.notices(redirected, "proposal/decision/next", [])
                    self.assertIn(SINGLE, json.dumps(redirected["rows"][0]["more"]))
                else:
                    answer = self.read("why", BATCH)
                    self.counts(answer, "partial", conflict_unknown=1)
                    self.notices(answer, BATCH, [(old_stem, "unknown")])

    def test_contrary_origin_self_link_and_short_id_cannot_prove_a_dispute(self):
        _, origin = self.link(origin="inferred")
        _, self_link = self.link(to=BATCH)
        _, short = self.link(to="decision/single")
        self.commit()
        answer = self.read("why", BATCH)
        self.counts(answer, "partial", conflict_unknown=3)
        expected = sorted([(origin, "unknown"), (self_link, "unknown"), (short, "unknown")])
        self.notices(answer, BATCH, expected)

    def test_notice_priority_is_not_file_order_and_raw_rows_cost_work(self):
        self.link(type="about")
        inferred = []
        for n in range(5):
            self.decision(f"b{n}")
            _, stem = self.link("inferred", to=f"proposal/decision/b{n}")
            inferred.append(stem)
        self.decision("z")
        _, z = self.link("confirmed", to="proposal/decision/z")
        self.commit()
        first = self.read("why", BATCH, work=1)
        self.counts(first, "partial", conflict_cut=1)
        final = self.read("why", BATCH, work=7)
        self.counts(final, "partial", conflicts=1, conflict_inferred=5, conflict_omitted=1)
        self.notices(final, BATCH, [(z, "declared")] + [(s, "inferred") for s in inferred[:4]])

    def test_no_fit_reports_the_omission_and_retry_recovers_the_notice(self):
        _, pair = self.link()
        self.commit()
        answer = self.read("context", SINGLE, "--budget-tokens", "1")
        self.counts(answer, "partial", conflicts=1, conflict_omitted=1)
        self.assertEqual(answer["rows"], [])
        notes = " ".join(answer["notes"])
        self.assertIn(SINGLE, notes)
        self.assertIn(f"{REL}/{pair}.json", notes)
        retry = self.read("context", SINGLE, "--budget-tokens", str(answer["trailer"]["needs"]))
        self.counts(retry, "complete", conflicts=1)
        self.notices(retry, SINGLE, [(pair, "declared")])

    def test_old_tree_uses_the_old_link_and_endpoint_blob(self):
        _, pair = self.link()
        self.commit()
        old = self.git("rev-parse", "HEAD:" + document("single"))
        self.link("retired")
        self.decision("single", "target_revision: v2\n")
        self.commit()
        now = self.read("why", BATCH, exit=0)
        self.counts(now, "complete")
        self.notices(now, BATCH, [])
        then = self.read("why", BATCH, "--at", "HEAD~1")
        self.counts(then, "complete", conflicts=1)
        notice, = self.notices(then, BATCH, [(pair, "declared")])
        self.assertIn(old[:12], json.dumps(notice))

    def test_rebuild_keeps_both_drift_signals_beside_the_dispute(self):
        self.decision("batch", "workflow_version: 3\naccepted_revision: design-v3:" + "0" * 64 + "\n",
                      "\n## Evidence\n\n⟦cite kind=proposal id=decision/single state=draft⟧\n")
        _, pair = self.link()
        self.commit()
        self.call(BINARY, "kb", "stale", document("batch"), exit=2)
        for rebuild in [False, True]:
            if rebuild:
                self.call(BINARY, "kb", "index", "rebuild")
            with self.subTest(rebuild=rebuild):
                answer = self.read("why", BATCH)
                self.counts(answer, "complete", conflicts=1)
                self.notices(answer, BATCH, [(pair, "declared")])
                for key in ["acceptance_changed", "stale"]:
                    self.assertEqual(answer["trailer"]["counts"][key], 1, answer)
                more = {m["label"]: m for m in answer["rows"][0]["more"]}
                self.assertEqual(more["acceptance"]["status"], "changed")
                self.assertEqual(more["evidence"]["status"], "stale")


if __name__ == "__main__":
    unittest.main()

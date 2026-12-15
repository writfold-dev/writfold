"""Histories that must not produce a pair, even with a readable winner."""
import json
from fixture import git
from history import read, rewrite, until


def duplicate(path, field):
    """A last-key-wins parser sees the original body and a valid digest."""
    item = read(path)
    path.write_text('{' + json.dumps(field) + ':"decoy",' + path.read_text()[1:])
    assert read(path) == item


def variants(h):
    plan = h.store / h.plan
    manifest = plan.parent / "manifest.json"
    manifest.unlink()
    h.save("missing-manifest")
    manifest.write_text('{"run_id":"decoy",' + manifest.read_text().lstrip()[1:])
    h.save("duplicate-manifest-key")
    manifest.write_text(manifest.read_text().replace(h.run, "run-decoy"))
    h.save("other-manifest")
    for done in plan.glob("done-*.json"):
        done.unlink()
    h.save("missing-predecessors")
    receipt = h.store / h.item(3)["evidence"]
    receipt.rename(receipt.with_name(receipt.name.upper()))
    h.save("case-alias")
    detour = plan / "splice-fix.1~converge~other.3.json"
    detour.unlink()
    h.save("gap")
    other = read(detour)
    other.update(ordinal=4, again=True)
    rewrite(plan / "splice-fix.1~converge~other.4.json", other)
    h.save("collision")

    splice = h.store / h.splice(3)
    event = read(splice)
    event["until"].append(until(event, "fixed"))
    rewrite(splice, event)
    h.save("duplicate-until")
    event = read(splice)
    event["again"] = False
    rewrite(splice, event)
    h.save("unintended")
    # Omission of the *last* event leaves no ordinal gap to detect.
    last = h.store / h.splice(max(h.events))
    last.unlink()
    last.symlink_to("a missing target")
    h.save("linked-splice")
    git(h.store, "add", "-A")
    git(h.store, "update-index", "--add", "--cacheinfo", "160000", h.at["original"],
        f"{h.plan}/splice-fix.1~converge~other.4.json")
    git(h.store, "commit", "-qm", "Submodule at a competing sibling slot")
    h.at["gitlink-splice"] = git(h.store, "rev-parse", "HEAD")
    git(h.store, "restore", "--staged", "--source", h.at["original"], "--", ".")
    duplicate(splice, "run")
    h.save("duplicate-event-key")
    duplicate(h.store / h.item(3)["evidence"], "run")
    h.save("duplicate-receipt-key")

    event = read(splice)
    nested, = event["includes"]
    snapshot = plan / "templates" / (nested["digest"].removeprefix("sha256:") + ".toml")
    snapshot.unlink()
    h.save("lost-snapshot")
    event["includes"].append(nested)
    rewrite(splice, event)
    h.save("duplicate-include")

    # The old-binary rehearsal has no witnesses to tamper with.
    if "witness" not in h.item(3):
        return
    repinned(h)
    for case in ("conflicting-pin", "extra-premise", "duplicate-premise", "wrong-repository",
                 "missing-premises", "wrong-scope", "wrong-standing"):
        event = read(splice)
        entry = until(event, "fixed")
        witness = entry["witness"]
        if case == "conflicting-pin":
            witness["receipt"] = h.receipt(6)["digest"]
        elif case == "extra-premise":
            witness["premises"].append("TASK-3")
        elif case == "duplicate-premise":
            witness["premises"][1] = witness["premises"][0]
        elif case == "wrong-repository":
            witness["repository_key"] = "sha256:" + "b" * 64
        elif case == "missing-premises":
            del witness["premises"]
        elif case == "wrong-scope":
            witness["scope"] = ["other/**"]
        else:
            entry["standing"] = "satisfied"
        rewrite(splice, event)
        h.save(case)


REPINS = ("other-run", "other-gate", "other-class", "record-subject", "bad-blob",
          "duplicate-row", "absent-rows", "other-definition", "receipt-scope")


def repinned(h):
    """Valid self-digests and agreeing reference pins do not suffice."""
    path = h.store / h.item(3)["evidence"]
    for case in REPINS:
        receipt = read(path)
        if case == "other-run":
            receipt["run"] += "-other"
        elif case == "other-gate":
            receipt["gate"] = "guard"
        elif case == "other-class":
            receipt["class"] = "observed"
        elif case == "record-subject":
            receipt["subject"]["record"] = {"id": "TASK-1", "digest": "sha256:" + "3" * 64}
        elif case == "bad-blob":
            receipt["premises"][0]["blob"] = "not-a-blob"
        elif case == "duplicate-row":
            receipt["premises"][1] = receipt["premises"][0]
        elif case == "absent-rows":
            del receipt["premises"]
        elif case == "other-definition":
            receipt["definition"]["digest"] = "sha256:" + "a" * 64
        else:
            receipt["definition"]["scope"] = ["misc/**"]
        rewrite(path, receipt)
        for rank in (2, 3):
            splice = h.store / h.splice(rank)
            event = read(splice)
            until(event, "fixed")["witness"]["receipt"] = receipt["digest"]
            rewrite(splice, event)
        h.save(case)


class Ambiguities:
    def test_no_result_from_an_ambiguous_or_unbound_history(self):
        for case in ("gap", "collision", "duplicate-until", "unintended", "lost-snapshot", "linked-splice",
                     "missing-manifest", "duplicate-manifest-key", "other-manifest",
                     "missing-predecessors", "case-alias", "gitlink-splice", "duplicate-include", "duplicate-event-key", "duplicate-receipt-key",
                     "conflicting-pin", "extra-premise", "duplicate-premise", "wrong-repository",
                     "missing-premises", "wrong-scope", "wrong-standing", *REPINS):
            with self.subTest(case=case):
                row = self.compare(3, case=case, exit=2)
                self.deltas(row, None, "unknown", "unknown", "unknown", "unknown")
                self.assertTrue(row["reason"])
                self.assertTrue(row["current"]["reason"])
                if case in ("linked-splice", "gitlink-splice"):
                    self.assertEqual(row["current"]["reason"], "history-nonregular")
                if case == "conflicting-pin":
                    self.assertTrue(row["prior"]["reason"])

    def test_no_static_first_observation(self):
        row = self.compare(2, exit=2)
        self.deltas(row, None, "unknown", "unknown", "unknown", "unknown")
        self.assertEqual(row["prior"]["round"], 1)
        self.assertTrue(row["prior"]["reason"])
        self.assertIsNone(row["prior"]["pin"])
        self.source(row["current"], 2)

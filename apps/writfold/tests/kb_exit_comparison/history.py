"""Freeze the CLI's filings, then commit one perturbation at a time for --at."""
import hashlib
import json
from pathlib import Path

from fixture import LAST, commit, git, record


def digest(item):
    body = {k: v for k, v in item.items() if k != "digest"}
    canonical = json.dumps(body, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
    return "sha256:" + hashlib.sha256(canonical.encode()).hexdigest()


def read(path):
    item = json.loads(path.read_text())
    assert item["digest"] == digest(item), path
    return item


def rewrite(path, item):
    item["digest"] = digest(item)
    path.write_text(json.dumps(item, sort_keys=True, indent=2, ensure_ascii=False) + "\n")


def until(event, gate):
    one, = (item for item in event["until"] if item["gate"] == gate)
    return one


class History:
    def __init__(self, seed):
        self.run = record(seed)
        self.store = seed / "kb"
        month = f"{self.run[4:8]}-{self.run[8:10]}"
        self.plan = f"runs/{month}/{self.run}/plan"
        self.events = {n: read(self.store / self.splice(n)) for n in range(2, LAST + 1)}
        self.receipts = {item["evidence"]: read(self.store / item["evidence"])
                         for event in self.events.values() for item in event["until"]}
        self.at = {"original": git(self.store, "rev-parse", "HEAD")}
        from ambiguity import variants
        variants(self)
        self.variants()

    def splice(self, rank):
        # The static first use is in fix.1, and ordinal 3 belongs to other.
        ordinal = 2 if rank == 2 else rank + 1
        return f"{self.plan}/splice-fix.1~converge~attempt.{ordinal}.json"

    def item(self, rank, gate="fixed"):
        return until(self.events[rank], gate)

    def receipt(self, rank, gate="fixed"):
        return self.receipts[self.item(rank, gate)["evidence"]]

    def save(self, name):
        self.at[name] = commit(self.store)
        git(self.store, "restore", "--source", self.at["original"], "--", ".")

    def variants(self):
        # Round 6 is the first to name this receipt. Keep round 5 intact:
        # the reader must not bridge either a missing 6 or a broken filing.
        receipt = self.store / self.item(6)["evidence"]
        splice = self.store / self.splice(6)
        receipt.unlink()
        self.save("missing")

        event = read(splice)
        until(event, "fixed").pop("witness", None)
        rewrite(splice, event)
        self.save("mixed")

        guard = Path(self.item(2, "guard")["evidence"])
        (self.store / guard.parent.parent / "evidence" / guard.stem / "log").unlink()
        self.save("retained-missing")

        # Simulate a /1 writer that knew neither optional binding, with
        # valid self-digests. Leave intact evidence for the other rounds.
        old = read(receipt)
        old["subject"].pop("repository_key", None)
        rewrite(receipt, old)
        rewrite(splice, event)
        self.save("legacy")

        event = read(splice)
        self.alias = self.item(6)["evidence"].replace("/gates/", "/gates/./")
        until(event, "fixed")["evidence"] = self.alias
        rewrite(splice, event)
        self.save("alias")

        # Leave the valid substitute checked out in both readers. An --at
        # read of the original must never pick these bytes or today's winner.
        receipt.write_bytes((self.store / self.item(2)["evidence"]).read_bytes())
        self.at["replaced"] = commit(self.store)

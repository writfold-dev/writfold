"""History is determined by tracked files, never the local pointer or merge order."""
import hashlib
import json

from fixture import (BY, IMPLEMENT, INVESTIGATE, ORIGINAL, REASON, REVIEW, SAME_CURRENT, STRATEGY,
                     commit, files, git, setup)


def revisions(h):
    records = {}
    for path in h.plan_dir.glob("*.json"):
        record = json.loads(path.read_text())
        if record["schema"] == "writfold-plan-revision/1":
            records[path.name] = record["digest"]
    return records


def recorded_parent(h, tip):
    """An independent encoder for the entire current cut, including raw whitespace."""
    def pairs(paths):
        return sorted((p.name, hashlib.sha256(p.read_bytes()).hexdigest()) for p in paths)
    events = pairs(p for p in h.plan_dir.glob("*.json") if not p.name.startswith("revise-"))
    policy = pairs((h.plan_dir.parent / "policy").glob("pin-*.json"))
    body = ["writfold:plan-parent:1", h.run, tip, events, policy]
    return "sha256:" + hashlib.sha256(json.dumps(body, separators=(",", ":")).encode()).hexdigest()


class Replay:
    def history(self, reader, genesis, closed):
        status = reader.plan("status", "--gates", "--budget-tokens", "40000")
        timeline = reader.kb("timeline", reader.run, "--budget-tokens", "40000")
        rows = [row for row in status["rows"] if row["kind"] == "revision"]
        self.assertEqual([row["parent"] for row in rows], [genesis, closed])
        self.assertEqual([row["before"] for row in rows], [list(ORIGINAL), [IMPLEMENT, REVIEW]])
        self.assertEqual([row["after"] for row in rows], [list(STRATEGY), [REVIEW, IMPLEMENT]])
        self.assertEqual([row["reason"] for row in rows], [REASON, "Review the reproduction first"])
        # Timeline uses recorded times, not chain order, including ties.
        events = [row for row in timeline["rows"] if row["kind"] == "revision"]
        self.assertCountEqual(rows, events)
        for row in rows:
            self.assertEqual((row["status"], row["by"], row["line"]), ("revised", BY, 1))
            source = reader.store / row["path"]
            self.assertEqual(source.parent, reader.plan_dir)
            record = json.loads(source.read_text())
            self.assertEqual((row["id"], row["recorded"]), (record["digest"], record["recorded"]))

    def test_two_epochs_with_a_close_and_two_cold_readers(self):
        h = setup(self.root / "seed")
        genesis = self.parent(h.plan("status"))
        self.assertEqual(genesis, recorded_parent(h, None))
        first = self.revise(h, genesis, STRATEGY)
        digest, = revisions(h).values()
        self.assertEqual(first, recorded_parent(h, digest))
        h.plan("advance")
        done = json.loads(next(h.plan_dir.glob("done-change.1~investigate*.json")).read_text())
        self.assertEqual(done["schema"], "writfold-plan-event/2")
        self.assertIn(digest, done.values())
        closed = self.parent(h.plan("status"))
        self.assertNotEqual(closed, first)
        self.assertEqual(closed, recorded_parent(h, digest))
        order = (REVIEW, IMPLEMENT)
        self.refused(h, first, order)
        tip = self.revise(h, closed, order, "Review the reproduction first")
        self.assertEqual(len(revisions(h)), 2)
        commit(h.store)
        receipts = self.receipts(h)
        for name in ("one", "two"):
            reader = h.clone(name)
            before = files(reader.pair)
            self.assertEqual(self.parent(reader.plan("status")), tip)
            self.history(reader, genesis, closed)
            self.route(reader, order, done=(INVESTIGATE,))
            self.assertEqual(self.receipts(reader), receipts)
            self.assertEqual(files(reader.pair), before)
            self.assertFalse((reader.store / ".git/writfold/current-run").exists())

    def test_later_splice_follows_the_revised_parent(self):
        h = setup(self.root / "seed")
        tip = self.revise(h, self.parent(h.plan("status")), STRATEGY)
        h.plan("use", "probe")
        child = INVESTIGATE + "/probe#1/trace"
        commit(h.store)
        reader = h.clone("cold")
        steps = self.route(reader, (child,) + STRATEGY)
        splice = json.loads((reader.store / steps[child]["path"]).read_text())
        self.assertEqual(splice["parent"], INVESTIGATE)
        self.assertEqual(splice["schema"], "writfold-plan-event/2")
        digest, = revisions(reader).values()
        self.assertIn(digest, splice.values())
        nested = self.parent(reader.plan("status"))
        self.assertNotEqual(nested, tip)
        self.refused(reader, nested, (child, INVESTIGATE, REVIEW, IMPLEMENT))
        reader.plan("advance")
        self.route(reader, STRATEGY, done=(child,))
        self.refused(reader, self.parent(reader.plan("status")), ORIGINAL)

    def test_later_loop_replays_at_the_recorded_revision(self):
        h = setup(self.root / "seed")
        self.revise(h, self.parent(h.plan("status")), STRATEGY)
        loop = INVESTIGATE + "/fix#1/try"
        (h.store / ".writfold/plans/fix.toml").write_text(
            'schema = "writfold-plan/1"\nname = "fix"\nsteps = ["try: unit loop=probe max=3"]\n')
        h.plan("use", "fix")
        for _ in range(2):
            h.plan("advance")
            h.plan("again")
        h.plan("advance")
        h.plan("again", exit=3)
        commit(h.store)
        for name in ("first", "second"):
            reader = h.clone(name)
            before = files(reader.pair)
            status = reader.plan("status", "--budget-tokens", "40000")
            step, = (r for r in status["rows"] if r["id"] == loop)
            self.assertEqual(step["loop"]["exit"], "spent")
            comparison = reader.plan("compare", loop, "--gate", "unit", "--round", "3",
                                     "--at", "HEAD")
            row, = comparison["rows"]
            self.assertIs(row["reused"], True)
            self.assertEqual((row["outcome"], row["prior"]["outcome"]), ("same", "fail"))
            self.assertEqual(files(reader.pair), before)

    def test_fork_has_no_winner(self):
        seed = setup(self.root / "seed")
        left, right = seed.clone("left"), seed.clone("right")
        parent = self.parent(seed.plan("status"))
        tip = self.revise(left, parent, STRATEGY)
        self.revise(right, parent, SAME_CURRENT, "Review before investigating")
        self.assertTrue(revisions(left).keys().isdisjoint(revisions(right)))
        self.union(left, right, tip, ORIGINAL)

    def test_same_current_close_in_another_clone_is_not_a_later_close(self):
        seed = setup(self.root / "seed")
        self.revise(seed, self.parent(seed.plan("status")), STRATEGY)
        commit(seed.store)
        left, right = seed.clone("left"), seed.clone("right")
        parent = self.parent(right.plan("status"))
        # Both would close investigate next. The done event belongs to the old epoch.
        tip = self.revise(left, parent, (INVESTIGATE, REVIEW, IMPLEMENT))
        right.plan("advance")
        self.route(right, (IMPLEMENT, REVIEW), done=(INVESTIGATE,))
        self.union(left, right, tip, STRATEGY)

    def union(self, left, right, tip, proposal):
        """Merge the same pair both ways: neither branch is authoritative."""
        left_head, right_head = commit(left.store), commit(right.store)
        records = revisions(left) | revisions(right)
        for local, other, head in ((left, right, right_head), (right, left, left_head)):
            git(local.store, "fetch", "-q", other.store, head)
            git(local.store, "merge", "-q", "--no-edit", head)
            self.assertEqual(revisions(local), records)
            before = files(local.pair)
            diagnostic = local.plan("status", exit=3)
            self.assertIn("revision", diagnostic.lower())
            local.plan("skip", "--reason", "would hide the conflict", "--by", BY, exit=3)
            self.refused(local, tip, proposal)
            self.assertEqual(files(local.pair), before)
        self.assertEqual(git(left.store, "rev-parse", "HEAD^{tree}"),
                         git(right.store, "rev-parse", "HEAD^{tree}"))

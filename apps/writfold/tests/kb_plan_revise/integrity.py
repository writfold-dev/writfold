"""A damaged revision history has no current route, even when each digest holds."""
import hashlib
import json

from fixture import (BY, IMPLEMENT, INVESTIGATE, ORIGINAL, REASON, REQUIRED, REVIEW,
                     STRATEGY, files, setup)


SECOND = (INVESTIGATE, REVIEW, IMPLEMENT)


def redigest(record):
    del record["digest"]
    body = json.dumps(record, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
    record["digest"] = "sha256:" + hashlib.sha256(body.encode()).hexdigest()
    return (json.dumps(record, indent=2, sort_keys=True, ensure_ascii=False) + "\n").encode()


def rewrite_event(path, record):
    raw = redigest(record)
    stem = path.stem.rsplit("~", 1)[0] if path.name.startswith(("done-", "skip-")) and len(path.stem.rsplit("~", 1)[-1]) == 8 else path.stem
    new_path = path.with_name(f"{stem}~{hashlib.sha256(raw).hexdigest()[:8]}.json")
    if new_path != path and path.exists():
        path.unlink()
    new_path.write_bytes(raw)
    return new_path


def revision_name(digest):
    return f"revise-{digest.removeprefix('sha256:')}.json"


def write_repin(policy, raw):
    suffix = hashlib.sha256(raw).hexdigest()[:8]
    with (policy / f"pin-2-{suffix}.json").open("xb") as pin:
        pin.write(raw)


class Integrity:
    def revised(self, name, *, required=False):
        h = setup(self.root / name, required=required)
        parent = self.parent(h.plan("status"))
        order = STRATEGY + REQUIRED if required else STRATEGY
        tip = self.revise(h, parent, order)
        path, = h.plan_dir.glob("revise-*.json")
        record = json.loads(path.read_text())
        self.assertEqual(path.name, revision_name(record.pop("digest")))
        self.assertTrue(record.pop("recorded"))
        self.assertIs(type(record["policy"]), int)
        self.assertEqual(record, {
            "schema": "writfold-plan-revision/1", "run": h.run, "previous": None,
            "parent": parent, "policy": 1, "steps": list(order), "reason": REASON, "by": BY,
            "author": {"kind": "unwitnessed", "witness": "none"},
        })
        return h, tip, path

    def second_revision(self, h, tip, first):
        fresh = self.revise(h, tip, SECOND)
        child, = set(h.plan_dir.glob("revise-*.json")) - {first}
        record = json.loads(child.read_text())
        self.assertEqual(child.name, revision_name(record["digest"]))
        self.assertEqual(record["previous"], json.loads(first.read_text())["digest"])
        self.assertEqual(record["parent"], tip)
        return fresh, child

    def obstructed(self, h, tip, order=ORIGINAL):
        before = files(h.pair)
        diagnostic = h.plan("status", exit=3)
        self.assertIn("revision", diagnostic.lower())
        h.plan("skip", "--reason", "would bypass broken history", "--by", BY, exit=3)
        self.refused(h, tip, order)
        self.assertEqual(files(h.pair), before)

    def test_deleted_or_edited_ancestor_with_surviving_child(self):
        for damage in ("deleted", "edited"):
            with self.subTest(damage=damage):
                h, tip, first = self.revised(damage)
                tip, _ = self.second_revision(h, tip, first)
                if damage == "deleted":
                    first.unlink()
                else:
                    record = json.loads(first.read_text())
                    record["reason"] = "Different justification"
                    first.write_text(json.dumps(record))
                self.obstructed(h, tip)

    def test_deleted_revision_with_surviving_close(self):
        h, _, first = self.revised("stranded")
        h.plan("advance")
        tip = self.parent(h.plan("status"))
        first.unlink()
        self.obstructed(h, tip, (REVIEW, IMPLEMENT))

    def test_redigested_child_still_has_to_replay(self):
        for field in ("parent", "previous", "steps", "policy"):
            with self.subTest(field=field):
                h, tip, first = self.revised(field)
                tip, child = self.second_revision(h, tip, first)
                record = json.loads(child.read_text())
                genesis = json.loads(first.read_text())["parent"]
                record[field] = {"parent": genesis, "previous": genesis,
                                 "steps": list(SECOND[:-1]), "policy": 2}[field]
                child.write_bytes(redigest(record))
                child.rename(child.with_name(revision_name(record["digest"])))
                self.obstructed(h, tip)

    def test_duplicate_revision_key_even_when_last_value_verifies(self):
        h, tip, first = self.revised("duplicate")
        original = first.read_text()
        first.write_text(original.replace("{", '{"policy":0,', 1))
        self.assertEqual(json.loads(first.read_text()), json.loads(original))
        self.obstructed(h, tip)

    def test_revision_alias_and_symlink(self):
        for damage in ("alias", "symlink"):
            with self.subTest(damage=damage):
                h, tip, first = self.revised(damage)
                if damage == "alias":
                    alias = revision_name(json.loads(first.read_text())["parent"])
                    first.with_name(alias).write_bytes(first.read_bytes())
                else:
                    target = first.rename(h.pair / first.name)
                    first.symlink_to(target)
                self.obstructed(h, tip)

    def test_parent_binds_historical_event_bytes_not_just_digest(self):
        h, tip, _ = self.revised("whitespace")
        event = next(h.plan_dir.glob("done-change.1~design*.json"))
        original = event.read_bytes()
        event.write_bytes(original + b"\n")
        self.assertEqual(json.loads(event.read_bytes()), json.loads(original))
        self.obstructed(h, tip)

    def test_invalid_snapshot_after_revision(self):
        h, tip, _ = self.revised("snapshot")
        snapshot, = (h.plan_dir / "templates").glob("*.toml")
        snapshot.write_text(snapshot.read_text() + "# changed bytes\n")
        self.obstructed(h, tip)

    def test_a_close_cannot_strand_an_interrupted_splice(self):
        h, _, _ = self.revised("unfinished")
        existing = set(h.plan_dir.glob("splice-*.json"))
        h.plan("use", "probe")
        splice, = set(h.plan_dir.glob("splice-*.json")) - existing
        splice.unlink()
        before = files(h.pair)
        for args in [("advance",), ("skip", "--reason", "would strand work", "--by", BY)]:
            with self.subTest(verb=args[0]):
                self.assertIn("interrupted splice", h.plan(*args, exit=3))
                self.assertEqual(files(h.pair), before)
        h.plan("use", "probe")
        self.route(h, (INVESTIGATE + "/probe#1/trace",) + STRATEGY)

    def test_a_shortened_checkpoint_cannot_publish_a_backwards_boundary(self):
        h, _, _ = self.revised("shortened")
        checkpoint = sorted((h.plan_dir.parent / "checkpoints").glob("*.md"))[-1]
        data = checkpoint.read_bytes()
        checkpoint.write_bytes(b"")
        before = files(h.pair)
        for args in [("advance",), ("skip", "--reason", "not yet", "--by", BY),
                     ("use", "probe")]:
            with self.subTest(verb=args[0]):
                self.assertIn("checkpoint", h.plan(*args, exit=3))
                self.assertEqual(files(h.pair), before)
        checkpoint.write_bytes(data)
        h.plan("advance")

    def test_a_merged_close_can_leave_a_splice_pin_unreachable(self):
        h, tip, _ = self.revised("unreachable")
        h.plan("advance")
        close = next(h.plan_dir.glob("done-change.1~investigate*.json"))
        data = close.read_bytes()
        close.unlink()
        existing = set(h.plan_dir.glob("splice-*.json"))
        h.plan("use", "probe")
        splice, = set(h.plan_dir.glob("splice-*.json")) - existing
        splice.unlink()
        # Two genuine writes at this tip: a close from one clone and
        # an interrupted splice from another. No retry can cover it now.
        close.write_bytes(data)
        self.obstructed(h, tip)

    def test_a_repin_cannot_bury_an_interrupted_splice(self):
        h, _, _ = self.revised("partial", required=True)
        existing = set(h.plan_dir.glob("splice-*.json"))
        h.plan("use", "probe")
        splice, = set(h.plan_dir.glob("splice-*.json")) - existing
        # Recreate the cut after the pin and before the splice was published.
        splice.unlink()
        self.weaken(h)
        before = files(h.pair)
        h.plan("repin", "--by", BY, "--reason", "cannot lose a pending pin", exit=3)
        self.assertEqual(files(h.pair), before)
        self.refused(h, self.parent(h.plan("status", exit=2)), ORIGINAL + REQUIRED)
        h.plan("use", "probe", exit=2)
        self.assertTrue(splice.exists())
        h.plan("repin", "--by", BY, "--reason", "the splice is complete")
        child = INVESTIGATE + "/probe#1/trace"
        self.route(h, (child,) + STRATEGY + REQUIRED)

    def test_broken_policy_inventory_even_with_a_valid_repin(self):
        for damage in ("same-sequence", "wrong-sequence", "wrong-hash", "duplicate", "removed"):
            with self.subTest(damage=damage):
                h, _, _ = self.revised(damage, required=True)
                self.weaken(h)
                h.plan("repin", "--by", BY, "--reason", "adopt the new lock list")
                tip = self.parent(h.plan("status"))
                policy = h.plan_dir.parent / "policy"
                repin, = policy.glob("pin-2-*.json")
                if damage == "removed":
                    first, = policy.glob("pin-1-*.json")
                    first.unlink()
                elif damage == "wrong-sequence":
                    repin.rename(policy / repin.name.replace("pin-2-", "pin-3-"))
                elif damage == "wrong-hash":
                    # Still valid JSON with the same digest, but a different file hash.
                    repin.write_bytes(repin.read_bytes() + b"\n")
                elif damage == "duplicate":
                    raw = repin.read_bytes().replace(b"{", b'{"seq":1,', 1)
                    repin.unlink()
                    write_repin(policy, raw)
                else:
                    # Two individually valid repins, both beyond the recorded cut.
                    record = json.loads(repin.read_text())
                    record["reason"] = "Another clone adopted the policy"
                    write_repin(policy, redigest(record))
                self.obstructed(h, tip, ORIGINAL + REQUIRED)

    def test_event_route_must_match_its_epoch_and_schema(self):
        for damage in ("retired", "missing", "route-on-v1", "duplicate"):
            with self.subTest(damage=damage):
                h, tip, first = self.revised(damage)
                _, child = self.second_revision(h, tip, first)
                # Both epochs could close investigate; only the second actually did.
                h.plan("advance")
                tip = self.parent(h.plan("status"))
                path = next(h.plan_dir.glob("done-change.1~investigate*.json"))
                event = json.loads(path.read_text())
                self.assertEqual(event["schema"], "writfold-plan-event/2")
                self.assertEqual(event["route"], json.loads(child.read_text())["digest"])
                if damage == "duplicate":
                    path.write_text(path.read_text().replace("{", '{"route":null,', 1))
                else:
                    if damage == "retired":
                        event["route"] = json.loads(first.read_text())["digest"]
                    elif damage == "missing":
                        del event["route"]
                    else:
                        event["schema"] = "writfold-plan-event/1"
                    rewrite_event(path, event)
                self.obstructed(h, tip, (IMPLEMENT, REVIEW))

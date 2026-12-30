"""A valid event digest cannot substitute for the work the step declared."""
import json

from fixture import BY, IMPLEMENT, INVESTIGATE, REVIEW, STRATEGY, setup
from integrity import rewrite_event


class Evidence:
    def test_first_revision_requires_the_declared_done_premises(self):
        h = setup(self.root / "premises")
        path = next(h.plan_dir.glob("done-change.1~design*.json"))
        event = json.loads(path.read_text())
        del event["premises"]
        rewrite_event(path, event)
        # Ask against the damaged cut itself, not a stale parent token.
        self.refused(h, self.parent(h.plan("status")), STRATEGY)

    def test_tip_requires_the_declared_done_work_even_without_a_child_revision(self):
        h = setup(self.root / "tip", review="review: repro premise=TASK-1")
        self.revise(h, self.parent(h.plan("status")), (REVIEW, IMPLEMENT, INVESTIGATE))
        h.plan("advance")
        tip = self.parent(h.plan("status"))
        path = next(h.plan_dir.glob("done-change.1~review*.json"))
        original = json.loads(path.read_text())
        met, = original["met"]
        premise, = original["premises"]
        for field, rows in (("met", []), ("met", [dict(met, gate="design")]), ("met", [met, met]),
                            ("premises", None), ("premises", [dict(premise, record="TASK-2")]),
                            ("premises", [premise, premise])):
            with self.subTest(field=field, rows=rows):
                event = original.copy()
                if rows is None:
                    del event[field]
                else:
                    event[field] = rows
                path = rewrite_event(path, event)
                self.obstructed(h, tip, (INVESTIGATE, IMPLEMENT))

    def test_posted_is_a_separate_step_word_not_an_agent_pin(self):
        h = setup(self.root / "post", review="review: deliver:pr-comment posted:pr-comment")
        self.revise(h, self.parent(h.plan("status")), (REVIEW, IMPLEMENT, INVESTIGATE))
        deny = h.store / ".writfold/deliveries/deny-internal.toml"
        deny.parent.mkdir(exist_ok=True)
        deny.write_text('schema = "writfold-deny/1"\naudience = "internal"\nrules = []\n')
        draft = h.pair / "draft.md"
        draft.write_text("The check passed.\n")
        h.kb("deliver", "prepare", "--mode", "pr-comment", "--from", draft, "--run", h.run)
        h.kb("deliver", "check", "--run", h.run)
        h.kb("deliver", "posted", "--ref", "review-1", "--by", BY, "--run", h.run)
        h.plan("advance")
        tip = self.parent(h.plan("status"))
        path = next(h.plan_dir.glob("done-change.1~review*.json"))
        event = json.loads(path.read_text())
        delivery, posted = event["met"]
        self.assertEqual((delivery["gate"], posted["gate"]),
                         ("deliver:pr-comment", "posted:pr-comment"))
        for rows in ([delivery], [delivery, posted, dict(posted, gate="agent:reviewer")]):
            event["met"] = rows
            path = rewrite_event(path, event)
            self.obstructed(h, tip, (INVESTIGATE, IMPLEMENT))

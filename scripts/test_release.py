#!/usr/bin/env python3
"""Tests for scripts/release, scripts/release_preflight.py and
scripts/release_cut.py (#366 to #368): the rules each check applies, the
resume and the step table of `cut`, and `publish`'s gate refusal, on
scratch Git repositories and stand-in binaries. Nothing here runs Docker,
gh, cargo or a gate. Run by the quality gate: python3 scripts/test_release.py
"""
from __future__ import annotations

import contextlib
import io
import importlib.machinery
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import release_cut as cut_mod  # noqa: E402
import release_preflight as pre  # noqa: E402


def load_release():
    loader = importlib.machinery.SourceFileLoader("release_script", str(HERE / "release"))
    spec = importlib.util.spec_from_loader("release_script", loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


def git(repo: Path, *args: str) -> str:
    env = dict(os.environ, GIT_AUTHOR_NAME="t", GIT_AUTHOR_EMAIL="t@example.com",
               GIT_COMMITTER_NAME="t", GIT_COMMITTER_EMAIL="t@example.com")
    return subprocess.run(["git", *args], cwd=repo, env=env, capture_output=True, text=True, check=True).stdout.strip()


def repo(tmp: Path) -> Path:
    root = tmp / "repo"
    root.mkdir()
    git(root, "init", "-q", "-b", "main")
    (root / "Cargo.toml").write_text('[workspace]\nversion = "1.0.0-dev.1"\n')
    git(root, "add", "-A")
    git(root, "commit", "-q", "-m", "start")
    return root


class ReleaseCard(unittest.TestCase):
    def test_dev_stamp_keeps_the_entire_suffix_on_both_transitions(self):
        stamp = load_release().dev_stamp
        patch = "0.6.0-dev.79.1"
        self.assertEqual(stamp("0.6.0-dev.79", patch), ("79", "79.1"))
        self.assertEqual(stamp(patch, "0.6.0-dev.80"), ("79.1", "80"))
        for unsupported in ("0.7.0-dev.80", "0.6.0", "0.6.0-dev.79.", "0.6.0-dev.79.x"):
            with self.assertRaises(SystemExit):
                stamp(patch, unsupported)


class PreflightRules(unittest.TestCase):
    def test_closed_by_reads_every_number_on_a_closing_line(self):
        log = "feat: x\n\nCloses #12 #13\nRefs #14\nfixes #15\nResolved #16\n"
        self.assertEqual(pre.closed_by(log), {12, 13, 15, 16})
        # GitHub reads a keyword anywhere in a message, e.g. in a subject.
        self.assertEqual(pre.closed_by("guard: x (Closes #393, Refs #392)\n"), {393})

    def test_unclosed_names_open_issues_no_commit_closes(self):
        issues = [{"number": 1, "state": "OPEN"}, {"number": 2, "state": "CLOSED"}, {"number": 3, "state": "OPEN"}]
        self.assertEqual(pre.unclosed(issues, "Closes #1\n"), [3])
        self.assertEqual(pre.unclosed(issues, "Closes #1 #3\n"), [])

    def test_spent_amend(self):
        recorded = [{"file": "a.rs", "function": "f", "mutants": ["m1"]}]
        live = {"claim": [{"file": "a.rs", "function": "f", "mutants": []}],
                "amend": [{"file": "a.rs", "function": "f", "kind": "mutant", "name": "m1"}]}
        self.assertEqual(pre.spent(live, recorded), [])
        done = {"claim": [{"file": "a.rs", "function": "f", "mutants": []}],
                "amend": [{"file": "a.rs", "function": "f", "kind": "mutant", "name": "m1"}]}
        self.assertEqual(len(pre.spent(done, [{"file": "a.rs", "function": "f", "mutants": []}])), 1)

    def test_admitted_image(self):
        ref, image = "writfold-tools@sha256:" + "a" * 64, "sha256:" + "a" * 64
        self.assertIsNone(pre.admitted([{"RepoDigests": [ref], "Id": image}], ref, image))
        self.assertIn("not in the Docker store", pre.admitted([], ref, image))
        self.assertIn("digest", pre.admitted([{"RepoDigests": [], "Id": image}], ref, image))
        self.assertIn("ID", pre.admitted([{"RepoDigests": [ref], "Id": "sha256:b"}], ref, image))

    def test_headroom_names_the_bytes_missing(self):
        floors = {"external": 100 * 2**30, "state": 64 * 2**30}
        lines = pre.headroom({"external": 90 * 2**30, "state": 70 * 2**30}, floors)
        self.assertEqual(len(lines), 1)
        self.assertIn("external", lines[0])
        self.assertIn(str(10 * 2**30) + " bytes", lines[0])

    def test_room_is_said_and_a_refusal_names_the_step(self):
        import writfold_preflight as gate_preflight
        floors = {"state": 64 * 2**30}
        self.assertEqual(gate_preflight.room_line({"state": 645 * 2**30}, floors),
                         "room free: state 645 GiB (floor 64 GiB)")
        refused = gate_preflight.refusal("insufficient state storage headroom", {"state": 52 * 2**30}, floors)
        self.assertIn("state 52 GiB (floor 64 GiB)", refused)
        self.assertIn("\nnext: free room", refused)
        other = gate_preflight.refusal("Docker daemon ID differs", {"state": 645 * 2**30}, floors)
        self.assertEqual(other, "Docker daemon ID differs")

    def test_the_claims_check_finds_ci_infra_from_a_detached_worktree_elsewhere(self):
        import writfold_preflight as gate_preflight
        with tempfile.TemporaryDirectory() as scratch:
            tmp = Path(scratch).resolve()
            (tmp / "work").mkdir()
            main = repo(tmp / "work")
            admission = tmp / "work/ci-infra/ci_infra/storage.py"
            admission.parent.mkdir(parents=True)
            admission.write_text("")
            lane = tmp / "cache/cut-v1/claims-tree"
            git(main, "worktree", "add", "-q", "--detach", str(lane))
            env = {k: v for k, v in os.environ.items() if k != "WRITFOLD_CI_INFRA"}
            env["WRITFOLD_CI_STATE"] = str(tmp / "no-state")
            with mock.patch.dict(os.environ, env, clear=True), mock.patch.object(gate_preflight, "ROOT", lane):
                # It gets past ci-infra to the next refusal; no Docker is asked.
                with self.assertRaisesRegex(ValueError, "No operator storage binding"):
                    gate_preflight.check()
                self.assertEqual(gate_preflight.infrastructure_of(lane), tmp / "work/ci-infra")
                os.environ["WRITFOLD_CI_INFRA"] = str(tmp / "set")
                self.assertEqual(gate_preflight.infrastructure_of(lane), tmp / "set")

    def test_ignored_tests(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "crates/a/tests").mkdir(parents=True)
            (root / "crates/a/tests/t.rs").write_text("#[test]\n#[ignore]\nfn t() {}\n")
            (root / "crates/a/tests/ok.rs").write_text("// #[ignore] in a comment is not an attribute\n")
            for tree in ("apps", "tools"):
                (root / tree).mkdir()
                (root / tree / "extra.rs").write_text("#[ignore]\nfn t() {}\n")
            self.assertEqual(pre.ignored_tests(root), ["apps/extra.rs", "crates/a/tests/t.rs", "tools/extra.rs"])

    def test_publish_uses_the_kb_package_not_member_order(self):
        release = load_release()
        packages = [{"name": "crawl", "version": "1"}, {"name": "writfold", "version": "2"}]
        release.sh = lambda *args: json.dumps({"packages": packages})
        self.assertEqual(release.product_tag(), "v2")
        packages.pop()
        with self.assertRaises(SystemExit):
            release.product_tag()

    def test_a_kernel_finding_its_claim_does_not_subsume_is_named_with_the_line_to_add(self):
        source = "\n".join([
            "fn paths_flaw(paths: &[u8]) -> bool {",   # 1
            "    paths[0] == 0",                        # 2
            "}",
            "",
            "impl Standing {",
            "    pub fn met(self) -> u8 {",             # 6
            "        self.0 + 1",                       # 7
            "    }",
            "}",
        ])
        def claim(function, **more):
            return {"file": "k.rs", "function": function, "total": "T", **more}
        def finding(rule, line, tier="kernel", severity="error"):
            return {"id": rule, "file": "k.rs", "line": line, "tier": tier, "severity": severity}
        both = [finding("TAU-P003", 2), finding("TAU-N001", 2, severity="warning"), finding("TAU-N001", 7)]
        said = pre.unsubsumed(both, [claim("paths_flaw"), claim("Standing::met", subsumes=["TAU-N001"])],
                              lambda _: source)
        self.assertEqual(said, ['k.rs: `paths_flaw`: add to its claim in proofs/claims.toml: '
                                'subsumes = ["TAU-N001", "TAU-P003"]'])
        # Claims that subsume pass, however stale the record that reports the
        # findings; other rules and other tiers are not this check's.
        covered = [claim("paths_flaw", subsumes=["TAU-N001", "TAU-P003"]),
                   claim("Standing::met", subsumes=["TAU-N001"])]
        others = [finding("TAU-D001", 2), finding("TAU-P003", 7, tier="edge")]
        self.assertEqual(pre.unsubsumed(both + others, covered, lambda _: source), [])
        self.assertIn("has no [[claim]]", pre.unsubsumed([finding("TAU-P003", 2)], [], lambda _: source)[0])

    def test_the_subsumes_check_reads_the_report_and_refuses_none(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "scripts").mkdir()
            (root / "proofs").mkdir()
            (root / "k.rs").write_text("fn paths_flaw(p: &[u8]) -> u8 {\n    p[0]\n}\n")
            (root / "proofs/claims.toml").write_text(
                '[[claim]]\nfile = "k.rs"\nfunction = "paths_flaw"\ntotal = "T"\n')
            tool = root / "scripts/tauten-check"

            def says(body: str) -> pre.Check:
                tool.write_text("#!/bin/sh\n" + body)
                tool.chmod(0o755)
                return pre.check_subsumes(pre.Context(root, "1.0.0", root))

            found = says("""echo '{"id":"TAU-P003","file":"k.rs","line":2,"tier":"kernel","severity":"error"}'\nexit 1\n""")
            self.assertFalse(found.ok)
            self.assertIn('k.rs: `paths_flaw`: add to its claim', found.detail)
            self.assertTrue(says("exit 0\n").ok)
            self.assertFalse(says("echo 'cargo-tauten not found'\nexit 2\n").ok)

    def test_a_wait_told_on_stderr_does_not_reach_a_json_answer(self):
        # cargo says "Blocking waiting for file lock" there (dev.88's third try).
        wait = ["sh", "-c", "echo '{}'; echo Blocking >&2"]
        self.assertEqual(pre.run(wait, Path("."), only_stdout=True), (0, "{}"))
        self.assertEqual(pre.run(wait, Path(".")), (0, "{}\nBlocking"))
        failed = ["sh", "-c", "echo why >&2; exit 3"]
        self.assertEqual(pre.run(failed, Path("."), only_stdout=True), (3, "why"))

    def test_a_stale_record_excuses_only_what_the_claims_step_clears(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "scripts").mkdir()
            (root / "toolchains.lock.json").write_text('{"artifacts": []}')
            tool = root / "scripts/tauten-check"

            def says(findings: list, code: int = 1) -> pre.Check:
                out = "".join(f"echo '{json.dumps(f)}'\n" for f in findings)
                tool.write_text(f"#!/bin/sh\n{out}exit {code}\n")
                tool.chmod(0o755)
                # No proofs/claims.json: the record is as stale as it gets.
                return pre.check_tauten(pre.Context(root, "1.0.0", root))

            stale = {"id": "TAU-R003", "file": "proofs/claims.json", "severity": "error"}
            kernel = {"id": "TAU-N001", "file": "k.rs", "line": 2, "tier": "kernel", "severity": "error"}
            core = {"id": "TAU-N001", "file": "v.rs", "line": 7, "tier": "core", "severity": "error"}
            owed = says([stale, kernel])
            self.assertTrue(owed.ok and owed.warn, owed.detail)
            refused = says([stale, kernel, core])
            self.assertFalse(refused.ok)
            self.assertEqual(refused.detail, "exit 1: 1 error(s), first: TAU-N001 v.rs:7")
            self.assertFalse(says([], code=2).ok)
            self.assertFalse(says([]).ok)

    def test_xtask_errors(self):
        report = {"diagnostics": [{"severity": "error", "rule": "budget", "path": "x.rs", "line": 3},
                                  {"severity": "warning", "rule": "w"}]}
        self.assertEqual(pre.xtask_errors(report), ["budget x.rs:3"])

    def test_pil_python_takes_the_first_that_imports_pil(self):
        found = pre.pil_python(["/bin/sh", sys.executable], lambda p: p == sys.executable)
        self.assertEqual(found, sys.executable)
        self.assertIsNone(pre.pil_python([sys.executable], lambda p: False))

    def test_report_names_every_failure(self):
        lines = pre.report([pre.Check("a", True, "fine"), pre.Check("b", False, "bad"),
                            pre.Check("c", True, "later", warn=True), pre.Check("d", False, "worse")])
        self.assertTrue(lines[0].startswith("preflight: ok   a"))
        self.assertTrue(lines[2].startswith("preflight: warn c"))
        self.assertEqual(lines[-1], "preflight: refused: b, d")

    def test_unknown_skip_is_refused(self):
        with self.assertRaises(SystemExit):
            pre.preflight(HERE.parent, "1.0.0", HERE, {"no-such-check"})

    def test_a_check_that_raises_is_a_failure(self):
        saved = pre.CHECKS
        try:
            pre.CHECKS = [("boom", lambda c: 1 / 0), ("fine", lambda c: pre.Check("fine", True, "x"))]
            results = pre.preflight(HERE.parent, "1.0.0", HERE)
        finally:
            pre.CHECKS = saved
        self.assertEqual([(r.name, r.ok) for r in results], [("boom", False), ("fine", True)])


class SpeedCheck(unittest.TestCase):
    """The `speed-check` preflight check (#1373): what would stop the timing
    step stops the preflight."""

    def check(self, commands: dict[str, str], binary: bool = False):
        """With only `commands` on PATH, each a shell script, and a built binary or none."""
        with tempfile.TemporaryDirectory() as scratch:
            tools, out = Path(scratch) / "bin", Path(scratch) / "out"
            tools.mkdir()
            for name, script in commands.items():
                (tools / name).write_text(f"#!/bin/sh\n{script}\n")
                (tools / name).chmod(0o755)
            if binary:
                (out / "0123456789ab").mkdir(parents=True)
                (out / "0123456789ab" / pre.ASSET).write_text("")
            with mock.patch.dict(os.environ, {"PATH": str(tools)}), mock.patch.object(pre, "OUT", out):
                return pre.check_speed(pre.Context(Path(scratch), "1.0.0", Path(scratch)))

    def test_missing_strace_is_refused(self):
        result = self.check({})
        self.assertFalse(result.ok)
        self.assertIn("no strace", result.detail)

    def test_a_strace_that_cannot_count_is_refused(self):
        result = self.check({"strace": "echo \"strace: unrecognized option '--seccomp-bpf'\" >&2; exit 1"})
        self.assertFalse(result.ok)
        self.assertIn("unrecognized option", result.detail)

    def test_no_binary_yet_passes_and_says_so(self):
        result = self.check({"strace": "exit 0", "git": "echo 0123456789abcdef"})
        self.assertTrue(result.ok, result.detail)
        self.assertIn("no release binary", result.detail)

    def test_a_binary_that_is_there_is_counted(self):
        ran = []

        def run(argv, *args, **kwargs):
            ran.append(argv)
            if argv[1:2] == ["scripts/kb_counts.py"]:
                return 1, "brief 3 of 2\nkb_counts: brief: 3 processes is past the budget of 2"
            return 0, "0123456789abcdef"

        with mock.patch.object(pre, "run", run):
            result = self.check({"strace": "exit 0"}, binary=True)
        self.assertFalse(result.ok)
        self.assertEqual(result.detail, "kb_counts: brief: 3 processes is past the budget of 2")
        self.assertTrue(ran[-1][-1].endswith("0123456789ab/" + pre.ASSET))


class ClaimTotals(unittest.TestCase):
    """The `claim-total` preflight check: the shape that stopped the first
    dev.88 cut, a claim whose `total` is about its function's loop."""
    SOURCE = """namespace Writfold.Core.Conform
open writfold_core

/-- The loop. -/
theorem approval_within_loop_spec (granted : Slice (alloc.vec.Vec U64)) (path : Slice U64)
    (found : Bool) :
    native.approval.within_loop granted path found 0#usize ⦃ r =>
      r = (found || Calculus.Approval.within (pathsOf granted) (path.val.map (·.val))) ⦄ := by
  sorry

theorem approval_within_implements (granted : Slice (alloc.vec.Vec U64)) (path : Slice U64)
    (h : path.val.length < 8) :
    native.approval.within granted path ⦃ r => r = true ⦄ := by
  sorry

theorem approval_within_of_lists (granted : Slice (alloc.vec.Vec U64)) (path : Slice U64) :
    native.approval.within granted path ⦃ r => r = true ⦄ := by
  sorry

theorem by_another_form : ∀ x, Total (native.approval.within x) := by
  sorry
end Writfold.Core.Conform
"""

    def decide(self, total: str) -> tuple[list[str], list[str]]:
        claim = {"lean": "writfold_core.native.approval.within", "total": "Writfold.Core.Conform." + total}
        return pre.total_subjects([claim], pre.lean_statements(self.SOURCE))

    def test_a_loop_theorem_is_refused(self):
        wrong, undecided = self.decide("approval_within_loop_spec")
        self.assertEqual(undecided, [])
        self.assertIn("is about `native.approval.within_loop`", wrong[0])

    def test_a_triple_about_the_function_passes(self):
        self.assertEqual(self.decide("approval_within_of_lists"), ([], []))

    def test_variables_out_of_the_functions_order_are_refused(self):
        """The statement that stopped dev.91.1 after every mutant had run."""
        then = """theorem mode_next_implements (current most : native.approval.Mode) (cycle : Bool) :
    native.mode.next current cycle most ⦃ r =>
      approvalModeOf r = x ⦄ := by
"""
        now = then.replace("(current most : native.approval.Mode) (cycle : Bool)",
                           "(current : native.approval.Mode) (cycle : Bool)\n    (most : native.approval.Mode)")
        claim = {"lean": "writfold_core.native.mode.next", "total": "mode_next_implements"}
        wrong, undecided = pre.total_subjects([claim], pre.lean_statements(then))
        self.assertEqual(undecided, [])
        self.assertIn("`current cycle most` and quantifies `current most cycle`", wrong[0])
        self.assertEqual(pre.total_subjects([claim], pre.lean_statements(now)), ([], []))

    def test_a_hypothesis_is_refused_unless_the_claim_assumes_it(self):
        wrong, _ = self.decide("approval_within_implements")
        self.assertIn("with no hypothesis", wrong[0])

    def test_the_gate_compares_totals_with_total_lean(self):
        spec = importlib.util.spec_from_file_location("total_check", HERE.parent / "proofs/total_check.py")
        check = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(check)
        claim = {"lean": "writfold_core.native.mode.next", "total": "C.mode_next_implements"}
        listed = "info: Total.lean:1:0: TOTAL C.mode_next_implements writfold_core.native.mode.next\n"
        self.assertEqual(check.refused([claim], listed), [])
        self.assertIn("in order", check.refused([claim], listed.replace("TOTAL", "SPEC"))[0])
        other = check.refused([claim], listed.replace("mode.next\n", "mode.step\n"))
        self.assertIn("is total over `writfold_core.native.mode.step`", other[0])

    def test_what_the_text_does_not_show_is_said_and_not_refused(self):
        for total in ("by_another_form", "not_in_any_file"):
            wrong, undecided = self.decide(total)
            self.assertEqual((wrong, len(undecided)), ([], 1), total)


class CutRules(unittest.TestCase):
    STATUS = ("gate quality [{q}] mechanical pass exit=0 at writfold@abc\n"
              "  why: x\ngate unit [{u}] mechanical pass exit=0 at writfold@abc\n")

    def test_gate_states_and_unmet(self):
        both = cut_mod.gate_states(self.STATUS.format(q="satisfied", u="satisfied"))
        self.assertEqual(cut_mod.unmet(both), [])
        stale_unit = cut_mod.gate_states(self.STATUS.format(q="satisfied", u="stale"))
        self.assertEqual(cut_mod.unmet(stale_unit), ["unit: stale"])
        self.assertEqual(cut_mod.unmet({"unit": "satisfied"}), ["quality: absent"])
        self.assertEqual(cut_mod.unmet({"unit": "satisfied", "quality": "attested"}), ["quality: attested"])

    def test_subject_commit(self):
        log = "c3 gates: v1.0.0-dev.10 quality\nc2 release: v1.0.0-dev.1 Refs #3\nc1 release: build things\n"
        self.assertEqual(cut_mod.subject_commit(log, "release: v1.0.0-dev.1"), "c2")
        self.assertIsNone(cut_mod.subject_commit(log, "gates: v1.0.0-dev.1"))
        self.assertEqual(cut_mod.subject_commit(log, "gates: v1.0.0-dev.10"), "c3")

    def test_gated_commit(self):
        message = "gates: v1 (Refs #1)\n\nGates for writfold@cb2ead77ff97 (writfold kb gate, run r): 2 of 2\n"
        self.assertEqual(cut_mod.gated_commit(message), "cb2ead77ff97")
        self.assertIsNone(cut_mod.gated_commit("gates: v1\n"))

    def test_only_record_differs(self):
        self.assertTrue(cut_mod.only_record_differs([]))
        self.assertTrue(cut_mod.only_record_differs(["proofs/claims.json"]))
        self.assertFalse(cut_mod.only_record_differs(["proofs/claims.json", "Cargo.toml"]))

    def test_table(self):
        records = [{"name": "a", "outcome": "failed", "seconds": 5, "commit": "x" * 40},
                   {"name": "b", "outcome": "skipped", "seconds": 0},
                   {"name": "a", "outcome": "ran", "seconds": 125.0}]
        text = cut_mod.table(records)
        self.assertIn("2m05s", text)
        self.assertNotIn("failed  ", text.splitlines()[1])
        self.assertIn("steps run: 1, skipped as done: 1, failed: 0", text)
        self.assertIn("| a | ran | 2m05s |", cut_mod.markdown_table(records))


def engine(tmp: Path, **kw) -> cut_mod.Cut:
    root = repo(tmp)
    kw.setdefault("docker", "true")  # no Docker in these tests
    return cut_mod.Cut(root=root, version="1.0.0-dev.2", out=tmp / "out", asset="writfold-x", site=tmp / "site",
                       kb=tmp / "kb", **kw)


def command_step(name: str, script: str) -> cut_mod.Step:
    """A step that runs `sh -c script` through the engine's `sh`."""
    return cut_mod.Step(name, f"run {name}", lambda c: c.sh(name, "sh", "-c", script))


FAKE_DOCKER = """#!/bin/sh
echo "$@" >> "{log}"
[ "$1" = ps ] && echo c0ffee00c0ffee
exit 0
"""


def marker_step(name: str, cut: cut_mod.Cut, fail: set[str], ran: list[str], **kw) -> cut_mod.Step:
    """A step that writes a marker file; done once the marker exists."""
    mark = cut.dir / f"{name}.done"

    def run(c):
        ran.append(name)
        if name in fail:
            raise cut_mod.StepFailed(f"{name} broke")
        mark.parent.mkdir(parents=True, exist_ok=True)
        mark.write_text("x")
        return "made"
    return cut_mod.Step(name, f"make {name}", run, lambda c: "marker" if mark.exists() else None, **kw)


class FullSet(unittest.TestCase):
    """#365: when a release must run every mutant."""

    def record(self, level: str, source: str = "observed", at: str = "c1") -> str:
        return json.dumps({"level": level, "commit": "c1",
                           "claims": [{"mutant_results": [{"mutant": "m", "source": source, "observed_at": at}]}]})

    def test_is_full(self):
        self.assertTrue(cut_mod.is_full(self.record("full")))
        # Resumed after an interruption on the same commit: observed there.
        self.assertTrue(cut_mod.is_full(self.record("full", "carried", "c1")))
        self.assertFalse(cut_mod.is_full(self.record("full", "carried", "c0")))
        self.assertFalse(cut_mod.is_full(self.record("ship")))
        self.assertFalse(cut_mod.is_full(None))
        self.assertFalse(cut_mod.is_full("{}"))

    def release(self, root: Path, level: str, number: int) -> None:
        (root / "proofs").mkdir(exist_ok=True)
        (root / "proofs/claims.json").write_text(self.record(level).replace('"c1"', f'"r{number}"'))
        git(root, "add", "-A")
        git(root, "commit", "-q", "-m", f"claims {number}")
        git(root, "tag", f"v1.0.0-dev.{number}")

    def test_owed(self):
        with tempfile.TemporaryDirectory() as directory:
            tmp = Path(directory)
            root, out = repo(tmp), tmp / "out"
            owed = lambda version="1.0.0-dev.99", full=False, end=False: \
                cut_mod.full_owed(root, out, version, full, end)
            self.release(root, "ship", 1)
            self.assertIn("no full claims record", owed())
            self.assertIsNone(owed(full=True))
            self.release(root, "full", 2)
            self.assertIsNone(owed())
            self.assertEqual(cut_mod.releases_since_full(root), 0)
            self.assertIn("stable tag", owed("1.0.0"))
            self.assertIn("milestone", owed(end=True))
            self.assertIsNone(owed(full=True, end=True))
            out.mkdir()

            def full_run(script: str) -> int:
                with mock.patch.object(cut_mod.sys, "stdout", io.TextIOWrapper(io.BytesIO())):
                    return cut_mod.full_run(["sh", "-c", script], root, out, dict(os.environ))

            note = lambda: cut_mod.full_note(root, out)
            # Stopped, or broken from outside: a full run is owed, and a ship
            # cut goes on.
            for script in ("echo 'FAIL m: expected [\'T\'] to fail, got []'; exit 1",
                           "echo 'FAIL m: errors outside the theorem files: [\'x\']'; exit 1",
                           "echo 'FAIL m: a step ran past its 600 s limit'; exit 1", "kill -9 $$"):
                self.assertNotEqual(full_run(script), 0)
                self.assertIsNone(owed(), script)
                self.assertIn("is owed since 20", note())
            first = (out / cut_mod.FULL_OWED).read_text()
            full_run("exit 1")
            self.assertEqual((out / cut_mod.FULL_OWED).read_text(), first)
            self.assertIn(f"0 of {cut_mod.FULL_EVERY}", note())
            # A verdict on a mutant blocks, even when the run is then killed.
            for line in ("FAIL m-1: the proofs still build against the mutated kernel",
                         "FAIL core m: the calculus still builds against the mutation",
                         "FAIL m: unexpected failing theorems [\'T\']",
                         "FAIL core m: expected [\'T\'] to fail, got [\'U\']"):
                full_run(f'printf "%s\\n" "{line}" >&2; kill -9 $$')
                self.assertIn("surviving or inexact", owed(), line)
                self.assertIsNone(owed(full=True))
                full_run("exit 1")  # an interrupted rerun does not lift it
                self.assertIn("surviving or inexact", owed(), line)
                self.assertEqual(full_run("true"), 0)
                self.assertIsNone(owed())
                self.assertIsNone(note())
            # Ten ship releases with no kernel/proof change since the last full
            # record do not force a redundant full mutant rerun (#1890).
            for number in range(3, 3 + cut_mod.FULL_EVERY):
                self.assertIsNone(owed(), number)
                self.release(root, "ship", number)
            self.assertIsNone(owed())
            # Once a proof/kernel input moves, the 10-release limit enforces `--full`.
            (root / "proofs/moved.lean").write_text("-- changed\n")
            git(root, "add", "-A")
            git(root, "commit", "-q", "-m", "proof edit")
            self.assertIn("limit", owed())
            full_run("exit 1")  # an owed run does not lift the limit
            self.assertIn("limit", owed())
            full_run("true")
            self.release(root, "full", 50)
            self.assertIsNone(owed())


class ClaimsMutants(unittest.TestCase):
    """#365: claims.toml declares exactly the mutants of proofs/mutants.py."""

    def test_missing_extra_and_changed(self):
        import claims_mutants as generated
        from types import SimpleNamespace as M
        a = M(name="a", file="f.rs", before='x "q"\n  y', after="z")
        b = M(name="b", file="f.rs", before="u", after="v")
        hand = 'version = 1\n\n[[claim]]\nfunction = "f"\n'
        text = generated.rewrite(hand, [a, b])
        self.assertEqual(generated.problems(text, [a, b]), [])
        self.assertEqual(generated.rewrite(text, [a, b]), text)
        self.assertEqual(generated.tomllib.loads(text)["mutant"][0]["before"], a.before)
        self.assertEqual(generated.problems(hand, [a]), ["a: missing"])
        self.assertEqual(generated.problems(text, [a]), ["b: not a mutant of proofs/mutants.py"])
        self.assertEqual(generated.problems(text.replace('after = "z"', 'after = "w"'), [a, b]),
                         ["a: differs from proofs/mutants.py"])
        extra = text + '\n[[mutant]]\nname = "c"\n'
        self.assertEqual(generated.problems(extra, [a, b]), ["c: a [[mutant]] outside the generated part"])
        direct = text.replace('after = "v"\n', 'after = "v"\ndirect = ["t"]\n')
        self.assertEqual(generated.problems(direct, [a, b]), ["b: differs from proofs/mutants.py"])

    def test_the_tree(self):
        done = subprocess.run([sys.executable, "-B", str(HERE / "claims_mutants.py"), "--check"],
                              capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)


class Engine(unittest.TestCase):
    def test_resume_skips_finished_steps_and_records_the_table(self):
        with tempfile.TemporaryDirectory() as t:
            tmp = Path(t)
            cut = engine(tmp)
            ran: list[str] = []
            fail = {"b"}
            plan = [marker_step(n, cut, fail, ran) for n in ("a", "b", "c")]
            self.assertEqual(cut.run(plan), 1)
            self.assertEqual(ran, ["a", "b"])
            fail.clear()
            again = cut_mod.Cut(root=cut.root, version=cut.version, out=cut.out, asset=cut.asset, site=cut.site, kb=cut.kb)
            self.assertEqual(again.run(plan), 0)
            self.assertEqual(ran, ["a", "b", "b", "c"])
            saved = json.loads((cut.dir / "steps.json").read_text())["steps"]
            self.assertEqual([(r["name"], r["outcome"]) for r in saved],
                             [("a", "ran"), ("b", "failed"), ("a", "skipped"), ("b", "ran"), ("c", "ran")])
            for record in saved:
                self.assertTrue({"started", "ended", "seconds", "commit"} <= set(record))
            self.assertIn("log", saved[1])

    def test_lanes_run_side_by_side_and_a_failure_stops_the_cut(self):
        with tempfile.TemporaryDirectory() as t:
            cut = engine(Path(t))
            ran: list[str] = []
            plan = [cut_mod.Lanes("x", [[marker_step("a", cut, set(), ran)],
                                        [marker_step("b1", cut, set(), ran), marker_step("b2", cut, set(), ran)]]),
                    marker_step("after", cut, set(), ran)]
            self.assertEqual(cut.run(plan), 0)
            self.assertEqual(sorted(ran), ["a", "after", "b1", "b2"])
            ran.clear()
            for mark in cut.dir.glob("*.done"):
                mark.unlink()
            plan[0].lanes[0] = [marker_step("a", cut, {"a"}, ran)]
            self.assertEqual(cut.run(plan), 1)
            self.assertNotIn("after", ran)

    def test_a_failed_lane_stops_its_sibling_lane(self):
        """#386: the sibling's command and its child are stopped as a process
        group, its labelled containers removed, its steps recorded `stopped`,
        and the cut ends long before the sibling would have."""
        with tempfile.TemporaryDirectory() as t:
            tmp = Path(t)
            docker = tmp / "docker"
            docker.write_text(FAKE_DOCKER.format(log=tmp / "docker.log"))
            docker.chmod(0o755)
            cut = engine(tmp, docker=str(docker), grace=2.0)
            pids, label = tmp / "pids", tmp / "label"
            long = (f'echo "$WRITFOLD_RELEASE_LABEL" > {label}; echo $$ > {pids}; '
                    f'sleep 60 & echo $! >> {pids}; wait')
            ran: list[str] = []
            plan = [cut_mod.Lanes("x", [
                [command_step("claims", f"while [ ! -s {pids} ]; do sleep 0.05; done; sleep 0.2; exit 3")],
                [command_step("build", long), marker_step("unit", cut, set(), ran)]]),
                marker_step("after", cut, set(), ran)]
            started = time.monotonic()
            self.assertEqual(cut.run(plan), 1)
            self.assertLess(time.monotonic() - started, 20)
            self.assertEqual(ran, [])
            leader, child = (int(x) for x in pids.read_text().split())
            self.assertFalse(cut_mod.group_alive(leader))
            self.assertFalse(Path(f"/proc/{child}").exists()
                             and "Z" != Path(f"/proc/{child}/stat").read_text().rsplit(")", 1)[1].split()[0])
            saved = {r["name"]: r for r in json.loads((cut.dir / "steps.json").read_text())["steps"]}
            self.assertEqual({n: r["outcome"] for n, r in saved.items()},
                             {"claims": "failed", "build": "stopped", "unit": "stopped"})
            self.assertIn("the other lane failed", saved["build"]["note"])
            self.assertIn("not started", saved["unit"]["note"])
            self.assertIn("stopped: 2", cut_mod.table(list(saved.values())))
            self.assertEqual(label.read_text().strip(), f"writfold.release.cut={os.getpid()}.1")
            calls = (tmp / "docker.log").read_text().splitlines()
            self.assertEqual(calls, [f"ps -aq --filter label=writfold.release.cut={os.getpid()}.1",
                                     "rm --force c0ffee00c0ffee"])

    def test_a_command_that_ignores_sigint_and_sigterm_is_killed(self):
        with tempfile.TemporaryDirectory() as t:
            tmp = Path(t)
            cut = engine(tmp, grace=0.3)
            pids = tmp / "pids"
            stubborn = f"trap '' INT TERM; echo $$ > {pids}; sleep 60 & echo $! >> {pids}; wait; wait; wait"
            plan = [cut_mod.Lanes("x", [
                [command_step("claims", f"while [ ! -s {pids} ]; do sleep 0.05; done; exit 1")],
                [command_step("build", stubborn)]])]
            started = time.monotonic()
            self.assertEqual(cut.run(plan), 1)
            self.assertLess(time.monotonic() - started, 10)
            self.assertFalse(cut_mod.group_alive(int(pids.read_text().split()[0])))
            outcomes = {r["name"]: r["outcome"] for r in cut.records}
            self.assertEqual(outcomes, {"claims": "failed", "build": "stopped"})

    def test_no_push_leaves_out_the_pushing_steps(self):
        with tempfile.TemporaryDirectory() as t:
            cut = engine(Path(t), no_push=True)
            ran: list[str] = []
            plan = [marker_step("local", cut, set(), ran), marker_step("publish", cut, set(), ran, pushes=True)]
            self.assertEqual(cut.run(plan), 0)
            self.assertEqual(ran, ["local"])

    def test_dry_run_changes_nothing(self):
        with tempfile.TemporaryDirectory() as t:
            cut = engine(Path(t), dry_run=True)
            ran: list[str] = []
            self.assertEqual(cut.run([marker_step("a", cut, set(), ran)]), 0)
            self.assertEqual(ran, [])
            self.assertFalse((cut.dir / "steps.json").exists())

    def test_commit_steps_on_a_scratch_repository(self):
        with tempfile.TemporaryDirectory() as t:
            cut = engine(Path(t), refs="#7", trailers=["Co-Authored-By: x <x@example.com>"])
            self.assertIsNone(cut_mod.prepare_done(cut))
            (cut.root / "Cargo.toml").write_text('[workspace]\nversion = "1.0.0-dev.2"\n')
            cut_mod.do_release_commit(cut)
            release = git(cut.root, "rev-parse", "HEAD")
            self.assertEqual(cut.release_commit(), release)
            message = git(cut.root, "log", "-1", "--format=%B")
            self.assertTrue(message.startswith("release: v1.0.0-dev.2 Refs #7\n"))
            self.assertTrue(message.endswith("Co-Authored-By: x <x@example.com>"))
            self.assertIn("release commit", cut_mod.prepare_done(cut))
            # Another changed file is not a release commit's.
            (cut.root / "other.txt").write_text("x")
            with self.assertRaises(cut_mod.StepFailed):
                cut_mod.do_release_commit(cut)
            (cut.root / "other.txt").unlink()
            # The claims record kept beside the table, then committed.
            self.assertIsNone(cut_mod.claims_done(cut))
            cut.dir.mkdir(parents=True, exist_ok=True)
            (cut.root / "proofs").mkdir()
            (cut.dir / "claims.json").write_text(json.dumps({"commit": release}))
            self.assertIn("kept in", cut_mod.claims_done(cut))
            self.assertIsNone(cut_mod.claims_commit_done(cut))
            cut_mod.do_claims_commit(cut)
            self.assertIn("recorded at", cut_mod.claims_commit_done(cut))
            claims = git(cut.root, "rev-parse", "HEAD")
            self.assertTrue(git(cut.root, "log", "-1", "--format=%s").startswith("proofs: claims for v1.0.0-dev.2 (Refs #7)"))
            # The gates commit names the gated commit.
            git(cut.root, "commit", "-q", "--allow-empty", "-m",
                f"gates: v1.0.0-dev.2 quality and unit satisfied\n\nGates for writfold@{claims[:12]} (run r): 2 of 2")
            self.assertEqual(cut.gated(), claims)
            self.assertIn("records the gates of", cut_mod.gates_done(cut))
            self.assertIn("gates are recorded", cut_mod.preflight_done(cut))

    def test_gates_use_the_build_of_the_gated_commit(self):
        """#367: R released, F fixes code, C adds only the proof record. Only
        R is built: no binary judges C, and the quality step builds C (from
        F's build when there is one) and runs the gate with it."""
        with tempfile.TemporaryDirectory() as t:
            tmp = Path(t)
            cut = engine(tmp)
            root = cut.root
            git(root, "commit", "-q", "--allow-empty", "-m", "release: v1.0.0-dev.2")
            release = git(root, "rev-parse", "HEAD")
            (root / "code.rs").write_text("fixed\n")
            git(root, "add", "-A")
            git(root, "commit", "-qm", "fix")
            fix = git(root, "rev-parse", "HEAD")

            def built(commit: str) -> Path:
                out = cut.build_dir(commit)
                out.mkdir(parents=True, exist_ok=True)
                binary = out / cut.asset
                binary.write_text(FAKE_GATE.format(mark=tmp / "ran-by"))
                binary.chmod(0o755)
                (out / f"{cut.asset}.sha256").write_text("x\n")
                return binary
            built(release)
            self.assertIsNone(cut.binary())  # the release build is not the fix's
            (root / "proofs").mkdir()
            (root / "proofs/claims.json").write_text("{}")
            git(root, "add", "-A")
            git(root, "commit", "-qm", "proofs: claims for v1.0.0-dev.2")
            claims = git(root, "rev-parse", "HEAD")
            self.assertIsNone(cut.binary())
            self.assertIsNone(cut_mod.gate_done("quality")(cut))
            # The quality step builds C with `scripts/release build`, then runs the gate with that build.
            (root / "scripts").mkdir()
            (root / "scripts/release").write_text(FAKE_RELEASE.format(out=cut.out, asset=cut.asset,
                                                                       gate=FAKE_GATE.format(mark=tmp / "ran-by"),
                                                                       log=tmp / "release.log"))
            note = cut_mod.do_gate("quality")(cut)
            self.assertIn("satisfied", note)
            self.assertEqual((tmp / "release.log").read_text().split(), ["build", claims])
            self.assertEqual((tmp / "ran-by").read_text().strip(), str(cut.build_dir(claims) / cut.asset))
            # With F built, C (and an empty gates commit after it) is judged by F's build.
            for path in cut.build_dir(claims).iterdir():
                path.unlink()
            fixed = built(fix)
            self.assertEqual(cut.binary(), fixed)
            git(root, "commit", "-q", "--allow-empty", "-m", "gates: v1.0.0-dev.2")
            self.assertEqual(cut.binary(), fixed)
            # A code change after the record is not covered by F's build.
            (root / "code.rs").write_text("again\n")
            git(root, "commit", "-qam", "another fix")
            self.assertIsNone(cut.binary())

    def test_touch_tracked(self):
        with tempfile.TemporaryDirectory() as t:
            root = repo(Path(t))
            self.assertEqual(cut_mod.touch_tracked(root), 1)


FAKE_GATE = """#!/bin/sh
case "$3" in
  run) echo "$0" > "{mark}" ;;
  status) if [ -f "{mark}" ]; then echo 'gate quality [satisfied] x'; else echo 'gate quality [stale] x'; fi ;;
esac
"""

FAKE_RELEASE = """import os, pathlib, sys
out = pathlib.Path("{out}") / sys.argv[2][:12]
out.mkdir(parents=True, exist_ok=True)
(out / "{asset}").write_text({gate!r})
(out / "{asset}").chmod(0o755)
(out / "{asset}.sha256").write_text("x")
with open("{log}", "a") as log:
    log.write(" ".join(sys.argv[1:]) + "\\n")
"""

FAKE = """#!/bin/sh
case "$3" in
  status) printf '%b' "$FAKE_STATUS" ;;
  lines) printf 'Gates for writfold@x: 2 of 2 satisfied\\nquality: satisfied q.json\\nunit: satisfied u.json\\n' ;;
esac
"""


class SiteStanding(unittest.TestCase):
    """The site checkout against a bare origin on this machine."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        tmp = Path(self.tmp.name)
        self.release = load_release()
        origin = tmp / "origin.git"
        subprocess.run(["git", "init", "-q", "--bare", "-b", "main", str(origin)], check=True)
        self.site, self.other = tmp / "site", tmp / "other"
        for clone in (self.site, self.other):
            subprocess.run(["git", "clone", "-q", str(origin), str(clone)], check=True,
                           stderr=subprocess.DEVNULL)
            git(clone, "config", "user.email", "t@example.invalid")
            git(clone, "config", "user.name", "t")
            git(clone, "symbolic-ref", "HEAD", "refs/heads/main")
        self.commit(self.other, "index.html", "one")
        git(self.other, "push", "-q", "origin", "HEAD")
        git(self.site, "pull", "-q", "origin", "main")

    def tearDown(self):
        self.tmp.cleanup()

    def commit(self, clone: Path, name: str, text: str) -> None:
        (clone / name).write_text(text + "\n")
        git(clone, "add", "-A")
        git(clone, "commit", "-q", "-m", name)

    def merged_on_github(self, name: str = "about.html") -> None:
        self.commit(self.other, name, "two")
        git(self.other, "push", "-q", "origin", "HEAD")

    def check(self):
        return pre.check_site(pre.Context(self.site, "1.0.0", self.site))

    def test_level_with_origin_passes(self):
        self.assertEqual(pre.site_standing(self.site), ("main", 0, 0))
        self.assertNotIn("origin/main", self.check().detail.replace("level with origin", ""))
        self.assertFalse(self.release.catch_up(self.site))

    def test_behind_is_refused_with_the_command(self):
        self.merged_on_github()
        check = self.check()
        self.assertFalse(check.ok)
        self.assertIn("1 behind origin/main", check.detail)
        self.assertIn(f"git -C {self.site} merge --ff-only origin/main", check.detail)

    def test_diverged_is_refused_and_never_rewritten(self):
        self.commit(self.site, "local.html", "mine")
        mine = git(self.site, "rev-parse", "HEAD")
        self.merged_on_github()
        check = self.check()
        self.assertFalse(check.ok)
        self.assertIn(f"git -C {self.site} rebase origin/main", check.detail)
        with self.assertRaises(SystemExit) as raised:
            self.release.catch_up(self.site)
        self.assertIn("diverged", str(raised.exception))
        self.assertEqual(git(self.site, "rev-parse", "HEAD"), mine)

    def test_a_move_after_the_preflight_is_taken_before_the_commit(self):
        self.assertEqual(pre.site_standing(self.site), ("main", 0, 0))
        builds = []

        def build():
            (self.site / "install.sh").write_text("stamped\n")
            builds.append((self.site / "about.html").exists())
            if len(builds) == 1:
                self.merged_on_github()

        with contextlib.redirect_stdout(io.StringIO()):
            self.release.land(self.site, "v1.0.0", build)
        # Built again over what came in, and pushed on top of it.
        self.assertEqual(builds, [False, True])
        git(self.other, "pull", "-q", "origin", "main")
        self.assertEqual((self.other / "install.sh").read_text(), "stamped\n")
        self.assertTrue((self.other / "about.html").exists())

    def test_a_move_that_meets_the_stamped_files_stops_before_the_commit(self):
        def build():
            (self.site / "about.html").write_text("stamped\n")
            self.merged_on_github()

        before = git(self.site, "rev-parse", "HEAD")
        with contextlib.redirect_stdout(io.StringIO()), self.assertRaises(SystemExit) as raised:
            self.release.land(self.site, "v1.0.0", build)
        self.assertIn("stash", str(raised.exception))
        self.assertEqual(git(self.site, "rev-parse", "HEAD"), before)
        self.assertEqual((self.site / "about.html").read_text(), "stamped\n")


class Publish(unittest.TestCase):
    """`publish` reads the gates through `writfold kb gate status` (#367)."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        tmp = Path(self.tmp.name)
        self.release = load_release()
        self.release.ROOT = repo(tmp)
        fake = tmp / "writfold"
        fake.write_text(FAKE)
        fake.chmod(0o755)
        self.env = dict(os.environ)
        os.environ["WRITFOLD_BIN"] = str(fake)

    def tearDown(self):
        os.environ.clear()
        os.environ.update(self.env)
        self.tmp.cleanup()

    def status(self, quality: str, unit: str) -> None:
        os.environ["FAKE_STATUS"] = CutRules.STATUS.format(q=quality, u=unit)

    def test_both_satisfied_is_gated(self):
        self.status("satisfied", "satisfied")
        self.assertEqual(self.release.gated("HEAD"), ["quality: satisfied q.json", "unit: satisfied u.json"])

    def test_a_unit_receipt_stale_by_scope_is_refused(self):
        self.status("satisfied", "stale")
        with self.assertRaises(SystemExit) as raised:
            self.release.gated("HEAD")
        self.assertIn("unit: stale", str(raised.exception))

    def test_a_quality_receipt_on_other_content_is_refused(self):
        self.status("stale", "satisfied")
        with self.assertRaises(SystemExit) as raised:
            self.release.gated("HEAD")
        self.assertIn("quality: stale", str(raised.exception))

    def test_a_commit_whose_tree_is_not_the_checkout_is_refused(self):
        self.status("satisfied", "satisfied")
        root = self.release.ROOT
        first = git(root, "rev-parse", "HEAD")
        (root / "Cargo.toml").write_text('[workspace]\nversion = "1.0.0-dev.2"\n')
        git(root, "commit", "-qam", "bump")
        with self.assertRaises(SystemExit) as raised:
            self.release.gated(first)
        self.assertIn("HEAD's tree", str(raised.exception))
        git(root, "commit", "-q", "--allow-empty", "-m", "gates")
        self.assertEqual(len(self.release.gated("HEAD~1")), 2)

    def test_reuse_build_only_across_the_record(self):
        root = self.release.ROOT
        out = Path(self.tmp.name) / "out"
        self.release.OUT = out
        built = git(root, "rev-parse", "HEAD")
        (out / built[:12]).mkdir(parents=True)
        for name in (*self.release.release_files(), "timing.json"):
            (out / built[:12] / name).write_text(name)
        (root / "proofs").mkdir()
        (root / "proofs/claims.json").write_text("{}")
        git(root, "add", "-A")
        git(root, "commit", "-qm", "claims")
        claims = git(root, "rev-parse", "HEAD")
        self.assertTrue(self.release.reuse_build(claims, out / claims[:12]))
        self.assertTrue((out / claims[:12] / "timing.json").is_file())
        # Both binaries and both checksums come across, or the build is not reused.
        self.assertTrue(all((out / claims[:12] / name).is_file() for name in self.release.release_files()))
        (root / "Cargo.toml").write_text("changed\n")
        git(root, "commit", "-qam", "code")
        code = git(root, "rev-parse", "HEAD")
        self.assertFalse(self.release.reuse_build(code, out / code[:12]))


def elf(*kinds: int) -> bytes:
    """A 64-bit little-endian ELF header with one program header of each kind."""
    header = bytearray(64)
    header[:6] = b"\x7fELF\x02\x01"
    header[32:40] = (64).to_bytes(8, "little")     # e_phoff
    header[54:56] = (56).to_bytes(2, "little")     # e_phentsize
    header[56:58] = len(kinds).to_bytes(2, "little")
    table = b"".join(k.to_bytes(4, "little") + bytes(52) for k in kinds)
    return bytes(header) + table


class TargetVolume(unittest.TestCase):
    def test_each_checkout_names_its_own_cache_and_labels_it_with_its_path(self):
        import writfold_gate as gate
        with tempfile.TemporaryDirectory() as scratch:
            names = set()
            for path in ("a/Claims Tree!", "b/Claims Tree!"):
                root = Path(scratch) / path
                root.mkdir(parents=True)
                with mock.patch.object(gate, "ROOT", root):
                    name = gate.worktree_id()
                self.assertRegex(name, r"^claims-tree-[0-9a-f]{8}$")
                names.add(name)
            self.assertEqual(len(names), 2)
        compose = (Path(__file__).resolve().parents[1] / "compose.yaml").read_text()
        self.assertIn("name: writfold-${WRITFOLD_WORKTREE:-manual}-rust-1.98.0-target", compose)
        self.assertIn("workstation.worktree: ${WRITFOLD_WORKTREE_PATH:-}", compose)


class UnitGroups(unittest.TestCase):
    """A failed test group runs once more alone, both runs kept (#1101)."""

    def run_groups(self, second: dict[str, int]) -> tuple[int, str, str]:
        import unit_tests
        calls: dict[str, int] = {}

        def fake(entry):
            name = entry[0]
            calls[name] = calls.get(name, 0) + 1
            code = second.get(name, 0) if calls[name] > 1 else 101 if name in second else 0
            word = "FAILED. 0 passed; 1 failed" if code else "ok. 1 passed; 0 failed"
            return name, code, f"---- {name}_test stdout ----\ntest result: {word}; 0 ignored;\n"

        found = [(name, Path(name), Path(".")) for name in ("a", "b")]
        out, err = io.StringIO(), io.StringIO()
        with mock.patch.object(unit_tests, "executables", lambda extra: found), \
                mock.patch.object(unit_tests, "run", fake), \
                mock.patch.object(unit_tests, "doctests", lambda extra: fake(("doctests",))), \
                mock.patch.object(sys, "argv", ["unit_tests.py"]), \
                contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = unit_tests.main()
        return code, out.getvalue(), err.getvalue()

    def test_a_group_that_passes_alone_is_named_and_counted_once(self):
        code, out, err = self.run_groups({"b": 0})
        self.assertEqual(code, 0)
        self.assertIn("unit: passed alone: b; first run exit 101, failing tests: b_test", out)
        self.assertIn("test result (first run): FAILED", out)
        self.assertEqual(out.count("test result: ok"), 3)
        self.assertNotIn("test result: FAILED", out)
        self.assertIn("unit: 3/3 test groups done", err)

    def test_a_group_that_fails_twice_fails_the_run(self):
        code, out, err = self.run_groups({"b": 101})
        self.assertEqual(code, 101)
        self.assertNotIn("passed alone", out)
        self.assertIn("test result (first run): FAILED", out)
        self.assertEqual(out.count("test result: FAILED"), 1)
        self.assertIn("failed twice: b", err)

    def test_the_gate_takes_passed_alone_only_with_the_first_failure(self):
        import writfold_gate
        said = "unit: passed alone: b; first run exit 101, failing tests: t\n"
        kept = ("     Running b\ntest result (first run): FAILED\n"
                "     Running b, alone, after it failed\ntest result: ok\n")
        self.assertEqual(writfold_gate.alone_names(kept + said), ["b"])
        for log in (said, "     Running b\n     Running b, alone, after it failed\n" + said):
            with self.assertRaisesRegex(ValueError, "first failure is not recorded"):
                writfold_gate.alone_names(log)

    def test_the_cut_stops_until_each_group_has_an_issue(self):
        import writfold_gate
        with tempfile.TemporaryDirectory() as t:
            tmp = Path(t)
            cut = engine(tmp)
            git = lambda *args: subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@t", *args],
                                               cwd=cut.root, check=True, capture_output=True)
            git("commit", "-q", "--allow-empty", "-m", f"release: v{cut.version}")
            with self.assertRaisesRegex(cut_mod.StepFailed, "no unit run"):
                cut_mod.do_known(cut)
            writfold_gate.record_alone(cut.root, ["kb::hook (test)"])
            # A later clean run of the same commit does not take it back.
            writfold_gate.record_alone(cut.root, [])
            git("commit", "-q", "--allow-empty", "-m", "claims")
            writfold_gate.record_alone(cut.root, [])
            with self.assertRaisesRegex(cut_mod.StepFailed, "--known 'kb::hook \\(test\\)=#N'"):
                cut_mod.do_known(cut)
            cut.known = {"kb::hook (test)": "#7"}
            self.assertEqual(cut_mod.do_known(cut), "kb::hook (test) #7")
            said: list[str] = []
            with mock.patch.object(cut, "say", said.append):
                cut.alone_summary()
            self.assertEqual(said, ["unit: kb::hook (test) passed only alone (#7)"])

    def test_the_cut_says_how_many_groups_are_done(self):
        with tempfile.TemporaryDirectory() as t:
            tmp = Path(t)
            docker = tmp / "docker"
            docker.write_text('#!/bin/sh\n[ "$1" = ps ] && echo c0ffee\n'
                              '[ "$1" = logs ] && echo "unit: 7/9 test groups done" >&2\nexit 0\n')
            docker.chmod(0o755)
            cut = engine(tmp, docker=str(docker), every=0.05)
            cut.where.lane = 0
            said: list[str] = []
            with mock.patch.object(cut, "say", said.append), cut.progress("unit"):
                until = time.monotonic() + 60  # a busy machine starts the fake docker late
                while not said and time.monotonic() < until:
                    time.sleep(0.05)
            self.assertEqual(said[0], "unit gate: 7/9 test groups done")


class Assets(unittest.TestCase):
    """The release holds two static binaries, each with its checksum (#413)."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)
        self.release = load_release()

    def tearDown(self):
        self.tmp.cleanup()

    def test_each_product_has_a_binary_and_a_checksum_in_order(self):
        names = self.release.release_files()
        self.assertEqual(names, ["writfold-x86_64-linux-musl", "writfold-x86_64-linux-musl.sha256",
                                 "writfold-crawl-x86_64-linux-musl", "writfold-crawl-x86_64-linux-musl.sha256",
                                 "writfold-agent-x86_64-linux-musl", "writfold-agent-x86_64-linux-musl.sha256"])
        self.assertEqual(self.release.PRODUCTS["writfold-crawl"], self.release.CRAWL_ASSET)
        self.assertEqual(self.release.PRODUCTS["writfold-agent"], self.release.AGENT_ASSET)

    def test_the_harness_is_built_from_its_own_package_under_the_release_version(self):
        manifest = (HERE.parent / "apps/writfold-agent/Cargo.toml").read_text()
        self.assertIn("version.workspace = true", manifest)

    def test_a_checksum_file_is_what_sha256sum_checks(self):
        (self.dir / "writfold-crawl-x86_64-linux-musl").write_bytes(b"crawl")
        self.release.checksum(self.dir, "writfold-crawl-x86_64-linux-musl")
        done = subprocess.run(["sha256sum", "-c", "writfold-crawl-x86_64-linux-musl.sha256"], cwd=self.dir,
                              capture_output=True, text=True, check=False)
        self.assertEqual(done.returncode, 0, done.stdout + done.stderr)
        (self.dir / "writfold-crawl-x86_64-linux-musl").write_bytes(b"changed")
        done = subprocess.run(["sha256sum", "-c", "writfold-crawl-x86_64-linux-musl.sha256"], cwd=self.dir,
                              capture_output=True, text=True, check=False)
        self.assertNotEqual(done.returncode, 0)

    def test_built_only_when_every_binary_and_checksum_is_there(self):
        for name in self.release.release_files()[:-1]:
            (self.dir / name).write_text("x")
        self.assertFalse(self.release.built_in(self.dir))
        (self.dir / self.release.release_files()[-1]).write_text("x")
        self.assertTrue(self.release.built_in(self.dir))

    def test_static_means_no_program_interpreter(self):
        for name, body, want in (("static", elf(1, 1), True), ("static-pie", elf(1, 2), True),
                                 ("interp", elf(3, 1), False), ("dynamic", elf(3, 2), False), ("script", b"#!/bin/sh\n" + bytes(80), False),
                                 ("short", b"\x7fELF", False)):
            path = self.dir / name
            path.write_bytes(body)
            self.assertEqual(self.release.is_static(path), want, name)
        self.assertFalse(self.release.is_static(Path("/bin/sh")))

    def test_smoke_refuses_a_dynamic_binary_and_a_wrong_version(self):
        path = self.dir / "fake"
        path.write_text("#!/bin/sh\necho 'fake 1.0.0-dev.1'\n")
        path.chmod(0o755)
        with self.assertRaises(SystemExit) as why:
            self.release.smoke(path, "1.0.0-dev.1")
        self.assertIn("not a static", str(why.exception))
        with self.assertRaises(SystemExit) as why:
            self.release.smoke(path, "9.9.9")
        self.assertIn("--version", str(why.exception))

    def test_a_binary_that_does_not_report_jemalloc_is_refused(self):
        path = self.dir / "fake"
        report = "#!/bin/sh\n[ \"$MALLOC_CONF\" = stats_print:true ] && printf '___ Begin jemalloc statistics ___\\n  opt.narenas: %s\\n' {} >&2\nexit 0\n"
        path.write_text(report.replace("{}", "1"))
        path.chmod(0o755)
        self.release.runs_jemalloc(path)
        for other in ("#!/bin/sh\nexit 0\n", report.replace("{}", "128")):
            path.write_text(other)
            with self.assertRaises(SystemExit) as why:
                self.release.runs_jemalloc(path)
            self.assertIn("jemalloc", str(why.exception))

    def test_a_binary_that_does_not_print_the_notices_is_refused(self):
        path = self.dir / "fake"
        path.write_text("#!/bin/sh\n[ \"$1\" = --licenses ] && echo notices\n")
        path.chmod(0o755)
        self.release.prints_licenses(path, b"notices\n")
        with self.assertRaises(SystemExit) as why:
            self.release.prints_licenses(path, b"other notices\n")
        self.assertIn("--licenses", str(why.exception))

    def test_the_notices_file_is_sorted_and_prints_equal_texts_once(self):
        import third_party_notices as notices
        one = ("b 1", "MIT", "", [("LICENSE", "Copyright B\r\n"), ("NOTICE", "shared  \n")])
        two = ("a 1", "MIT", "An Author", [("LICENSE", "shared")])
        text = notices.render([one, two], [])
        self.assertEqual(text, notices.render([two, one], []))
        self.assertLess(text.index("a 1"), text.index("b 1"))
        self.assertEqual(text.count("\nshared\n"), 1)
        self.assertIn("texts: LICENSE [2], NOTICE [1]", text)

    def test_cut_counts_a_build_done_only_with_the_extra_binaries_too(self):
        cut = engine(self.dir, extras=("writfold-y",))
        out = cut.build_dir(cut.head())
        out.mkdir(parents=True)
        for name in ("writfold-x", "writfold-x.sha256"):
            (out / name).write_text("x")
        self.assertIsNone(cut_mod.build_done(cut))
        for name in ("writfold-y", "writfold-y.sha256"):
            (out / name).write_text("x")
        self.assertIn("built", cut_mod.build_done(cut) or "")

    def test_publish_uploads_every_binary_and_checks_every_download(self):
        release = self.release
        out = self.dir / "out"
        out.mkdir()
        calls: list[tuple[str, ...]] = []

        def sh(*args, **kw):
            calls.append(args)
            return "deadbeef" if args[:2] == ("git", "rev-parse") else ""

        release.sh = sh
        release.gated = lambda commit: ["quality: satisfied"]
        release.timing = lambda commit: out
        release.product_tag = lambda: "v1"
        release.notes = lambda tag: "notes\n"
        release.subprocess = type("P", (), {"run": staticmethod(lambda *a, **k: type("R", (), {"returncode": 1})())})
        release.publish("HEAD")
        create = next(c for c in calls if c[:3] == ("gh", "release", "create"))
        uploaded = [Path(a).name for a in create if a.startswith(str(out) + "/") and not a.endswith("notes.md")]
        self.assertEqual(uploaded, release.release_files())
        checked = [c[2] for c in calls if c[:2] == ("sha256sum", "-c")]
        self.assertEqual(checked, [f"{a}.sha256" for a in release.PRODUCTS.values()])


class TautenStep(unittest.TestCase):
    """scripts/tauten_step.py: the binary it runs, and a stale proof record."""

    def test_cargo_tauten_names_the_binary(self):
        import tauten_step
        self.assertEqual(tauten_step.tauten({"CARGO_TAUTEN": "/pinned/cargo-tauten"}),
                         ["/pinned/cargo-tauten", "tauten"])
        self.assertEqual(tauten_step.tauten({}), ["cargo", "tauten"])

    def test_workspace_result_is_kept_before_the_committed_copy_starts(self):
        import tauten_step
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            producer = mock.Mock(root=root, evidence=root, env={})

            def calibrate(tree, env, timeout):
                self.assertEqual((root / "tauten-check.stdout").read_text(), "finding")
                producer.record.assert_called_once_with("tauten-check", False, exit_status=1,
                                                        tool="cargo-tauten 1")
                return [("committed-passes", False, "copy failed")]

            with mock.patch.object(tauten_step, "version", return_value="cargo-tauten 1"), \
                    mock.patch.object(tauten_step, "pinned", return_value="1"), \
                    mock.patch.object(tauten_step, "stale_record", return_value=None), \
                    mock.patch.object(tauten_step, "check", return_value=(1, "finding")), \
                    mock.patch.object(tauten_step, "calibrations", calibrate):
                tauten_step.run(producer)
            producer.record.assert_called_with("tauten-calibration-committed-passes", False,
                                               output="copy failed")

    def test_committed_copy_calibration_is_package_scoped(self):
        import tauten_step
        by_name = {name: pkg for name, _plant, pkg, _held in tauten_step.CALIBRATIONS}
        self.assertEqual(by_name["committed-passes"], "writfold")
        top_names = [s.name for s in cut_mod.plan() if hasattr(s, "name")]
        self.assertNotIn("tauten-check", top_names)
        self.assertNotIn("rustfmt", top_names)

    def test_parallel_workspace_tauten_runs_structure_and_every_member(self):
        import tauten_step
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            (root / "Cargo.toml").write_text('[workspace]\nmembers = ["crates/a", "crates/b"]\n')
            for name in ("a", "b"):
                (root / "crates" / name).mkdir(parents=True)
                (root / "crates" / name / "Cargo.toml").write_text(f'[package]\nname = "{name}"\n')
            seen = []

            def fake_run(tree, env, timeout, extra):
                seen.append(tuple(extra))
                return (1, "boom\n") if extra == ["--package", "b"] else (0, f"{extra}\n")

            with mock.patch.object(tauten_step, "stale_record", return_value=None), \
                    mock.patch.object(tauten_step, "run_one", fake_run):
                code, out = tauten_step.check(root, root / ".git", {}, 60)
            self.assertEqual(code, 1)
            self.assertIn(("--structure-only",), seen)
            self.assertIn(("--package", "a"), seen)
            self.assertIn(("--package", "b"), seen)
            self.assertIn("boom", out)

    def test_nested_lanes_run_unit_beside_replay(self):
        with tempfile.TemporaryDirectory() as t:
            cut = engine(Path(t))
            ran: list[str] = []
            plan = [
                cut_mod.Lanes("outer", [
                    [marker_step("claims", cut, set(), ran)],
                    [marker_step("build", cut, set(), ran),
                     cut_mod.Lanes("inner", [
                         [marker_step("unit", cut, set(), ran)],
                         [marker_step("replay", cut, set(), ran)],
                     ])],
                ]),
            ]
            self.assertEqual(cut.run(plan), 0)
            self.assertEqual(set(ran), {"claims", "build", "unit", "replay"})
            self.assertLess(ran.index("build"), ran.index("unit"))
            self.assertLess(ran.index("build"), ran.index("replay"))

    def test_preflight_defers_tauten_when_claims_fresh_and_skips_on_same_head(self):
        import release_preflight
        import tauten_step
        with tempfile.TemporaryDirectory() as folder:
            cut = engine(Path(folder))
            seen_skips = []

            def fake_preflight(root, version, site, skip):
                seen_skips.append(set(skip))
                return [release_preflight.Check("tree", True, "ok")]

            with mock.patch.object(tauten_step, "stale_record", return_value=None), \
                    mock.patch.object(release_preflight, "preflight", fake_preflight):
                note = cut_mod.do_preflight(cut)
            self.assertIn("tauten deferred to quality", note)
            self.assertEqual(seen_skips, [{"tauten-check", "claim-subsumes"}])

            # On a stale record or full cut, preflight still runs tauten upfront.
            seen_skips.clear()
            with mock.patch.object(tauten_step, "stale_record", return_value="stale"), \
                    mock.patch.object(release_preflight, "preflight", fake_preflight):
                cut_mod.do_preflight(cut)
            self.assertEqual(seen_skips, [set()])

            # Once preflight passes on HEAD, preflight_done skips on resume.
            head = cut.head()
            self.assertIsNone(cut_mod.preflight_done(cut))
            cut.record({"name": "preflight", "outcome": "ran", "commit": head})
            self.assertIn(head[:12], cut_mod.preflight_done(cut) or "")

    def test_a_stale_record_is_said_and_nothing_else(self):
        import tauten_step
        records = {}

        class Producer:
            root, env = Path("."), {}

            def record(self, name, passed, **details):
                records[name] = (passed, details)

        stale = "tauten-check: proofs/claims.json was recorded at abc; ..."
        ran = []

        def calibrations(root, env, timeout, named=None):
            ran.append(named)
            return [("stale-record-named", True, "")]

        with mock.patch.object(tauten_step, "version", return_value="cargo-tauten 1"), \
                mock.patch.object(tauten_step, "pinned", return_value="1"), \
                mock.patch.object(tauten_step, "stale_record", return_value=stale), \
                mock.patch.object(tauten_step, "calibrations", calibrations):
            tauten_step.run(Producer())
        self.assertEqual(ran, [["stale-record-named"]])
        self.assertEqual(records.pop("tauten-calibration-stale-record-named"), (True, {}))
        self.assertEqual(records.pop("tauten-check"), (False, {"reason": stale, "tool": "cargo-tauten 1"}))
        self.assertEqual(records, {f"tauten-calibration-{name}": (False, {"reason": stale})
                                   for name in ("committed-passes", "outward-layer-named", "unchecked-add-named")})


class CoreMutants(unittest.TestCase):
    """`claims` calibrates the core mutants laws/core_mutants.py --stale names
    against the record's commit (#390); a full run, or a record without a
    commit, calibrates all of them."""

    def test_ship_asks_for_the_stale_ones_since_the_record(self):
        release = load_release()
        calls = []
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "proofs").mkdir()
            release.ROOT = root
            release.sh = lambda *args, **_: calls.append(args) or "a,b"
            self.assertEqual(release.core_mutants("ship"), "all")
            (root / "proofs/claims.json").write_text(json.dumps({"commit": "c0ffee"}))
            self.assertEqual(release.core_mutants("full"), "all")
            self.assertEqual(release.core_mutants("ship"), "a,b")
            self.assertEqual(calls, [("python3", "laws/core_mutants.py", "--stale", "c0ffee")])
            release.sh = lambda *args, **_: ""
            self.assertEqual(release.core_mutants("ship"), "all")


class CoreMutantFailure(unittest.TestCase):
    """A failed core mutant keeps tauten from recording the claims: in the
    first claims run of v0.6.0-dev.87 the gate failed on this line, and the
    claims were recorded."""
    LINE = ("FAIL core grants-law-join: expected ['Calculus.Grants.meet_exact'] to fail, got "
            "['Calculus.Grants.lend_narrow', 'Calculus.Grants.meet_exact']\n")
    STAGE = "[10278s] core mutants: those whose entry or calculus cone changed since the record\n"

    def results(self, output: str, status: int) -> list[dict]:
        path = HERE.parent / "proofs/tauten_gate.py"
        spec = importlib.util.spec_from_file_location("tauten_gate", path)
        gate = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(gate)
        said = io.StringIO()
        with contextlib.redirect_stdout(said):
            gate.core_failure(output, status)
        return [json.loads(line.removeprefix("TAUTEN-PROOFS ")) for line in said.getvalue().splitlines()]

    def test_the_line_is_reported_and_the_record_is_refused(self):
        mutant, refused = self.results(self.STAGE + self.LINE, 1)
        self.assertEqual((mutant["mutant"], mutant["status"]), ("grants-law-join", "survived"))
        self.assertIn("Calculus.Grants.lend_narrow", mutant["detail"])
        # tauten writes no record when a stage named `preflight` is not ok.
        self.assertEqual((refused["stage"], refused["status"]), ("preflight", "fail"))
        self.assertIn("grants-law-join", refused["detail"])

    def test_a_stage_that_fails_without_such_a_line_is_refused_too(self):
        (refused,) = self.results(self.STAGE + "FAIL: calculus claims no core mutant names\n", 1)
        self.assertEqual(refused["stage"], "preflight")

    def test_nothing_is_refused_when_the_gate_passes_or_fails_earlier(self):
        self.assertEqual(self.results(self.STAGE + "[9s] proofs gate: OK\n", 0), [])
        self.assertEqual(self.results("FAIL run-x: unexpected failing theorems\n", 1), [])
        # A kernel mutant failed after the core ones passed: not a core failure.
        later = self.STAGE + "[9s] mutant calibration\nFAIL run-x: unexpected failing theorems\n"
        self.assertEqual(self.results(later, 1), [])

    def test_core_mutants_run_before_the_kernel_ones(self):
        gate = (HERE.parent / "proofs/gate.sh").read_text()
        order = [gate.index(text) for text in ('lake env lean Audit.lean', 'python3 proofs/total_check.py',
                                               'python3 laws/core_mutants.py --only',
                                               'python3 proofs/mutants.py "$@"', 'stamp "proofs gate: OK"')]
        self.assertEqual(order, sorted(order))


class AtRisk(unittest.TestCase):
    """The mutants run first and pre-checked (#364, #401): new or changed
    ones, then those an existing file is newly exposed to, then those only
    new files are; `proofs try` gets the names as separate arguments."""

    def setUp(self):
        self.release = load_release()
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        (root / "proofs").mkdir()
        (root / "proofs/claims.toml").write_text(
            '[[claim]]\nlean = "a"\nmutants = ["n1", "e1", "e2", "f1"]\n'
            '[[claim]]\nlean = "b"\nmutants = ["f2"]\n')
        self.release.ROOT = root
        self.exposed = {"existing": ["e1", "gone", "n1", "e2"], "new": ["f1", "e1", "f2"]}
        self.calls = []

        def sh(*args, **_):
            self.calls.append(args)
            return "n1" if "--changed" in args else json.dumps(self.exposed)
        self.release.sh = sh

    def tearDown(self):
        self.tmp.cleanup()

    def test_order_without_repeats_or_unknown_names(self):
        self.assertEqual(self.release.at_risk(), (["n1"], ["e1", "e2"], ["f1", "f2"]))
        self.assertIn(("python3", "scripts/mutant_cones.py", "--exposed"), self.calls)

    def test_try_passes_separate_names_and_the_core_mutants_it_is_given(self):
        seen = {}

        def run(args, **kwargs):
            seen["args"], seen["core"] = args, kwargs["env"]["WRITFOLD_CORE_MUTANTS"]
            return subprocess.CompletedProcess(args, 0)
        old, subprocess.run = subprocess.run, run
        try:
            self.assertEqual(self.release.try_mutants("cargo-tauten", ["a", "b"]), 0)
            self.assertEqual(seen["args"], ["cargo-tauten", "tauten", "proofs", "try", "--mutants", "a", "b"])
            self.assertEqual(seen["core"], "none")
            self.assertEqual(self.release.try_mutants("cargo-tauten", ["a"], "c1,c2"), 0)
            self.assertEqual(seen["core"], "c1,c2")
            # cargo-tauten 0.9.1 reads a comma list and refuses an unknown name
            # itself (exit 2 before the gate), so the name goes through as is.
            self.assertEqual(self.release.try_mutants("cargo-tauten", ["a,b"]), 0)
            self.assertEqual(seen["args"][-1], "a,b")
        finally:
            subprocess.run = old

    def test_precheck_only_when_an_existing_file_is_exposed(self):
        tried = []
        self.release.try_mutants = lambda _, names, core: tried.append(names) or 0
        self.release.precheck("t", ["n1"], [])
        self.assertEqual(tried, [])
        self.release.precheck("t", ["n1"], ["e1"])
        self.assertEqual(tried, [["n1", "e1"]])
        self.release.try_mutants = lambda _, names, core: 1
        with self.assertRaises(SystemExit) as stop:
            self.release.precheck("t", [], ["e1"])
        self.assertIn("the gate was not started", str(stop.exception))


class TryNamesCoreMutants(unittest.TestCase):
    """`claims --try` runs the stale core mutants too, also when no kernel
    mutant changed (a core list that grew must not fail hours into a cut)."""

    def test_stale_core_alone_is_tried(self):
        release = load_release()
        seen = []
        release.tauten_binary = lambda: "cargo-tauten"
        release.at_risk = lambda: ([], [], [])
        release.say = lambda text: None
        release.try_mutants = lambda tauten, names, core="none": seen.append((names, core)) or 0
        release.core_mutants = lambda level: "c1,c2"
        release.try_first()
        self.assertEqual((len(seen[0][0]), seen[0][1]), (1, "c1,c2"))
        release.core_mutants = lambda level: "none"
        release.try_first()
        self.assertEqual(len(seen), 1)


def ship_plan_text(stale: int, run: int, why: str = "input `proofs:proofs/bounded.json` moved",
                   own: str = "its claim is stale") -> str:
    """What `cargo tauten proofs --level ship --plan` prints (cargo-tauten 0.9.1), in its own words."""
    lines = ["ship plan for /repo (working tree; nothing is started or written)", "",
             f"claims: {stale} stale, 2 fresh",
             "  fresh  crates/writfold-core/src/a.rs `kept`", "  fresh  crates/writfold-core/src/a.rs `held`"]
    lines += [f"  stale  crates/writfold-core/src/native/read.rs `claim{n}`: {why}" for n in range(stale)]
    lines += ["", f"mutants: {run} to run, 1 reused"]
    lines += [f"  run    mutant-{n} ({own})" for n in range(run)]
    lines += ["  reuse  mutant-kept", "", "refusals: none", ""]
    return "\n".join(lines)


class ShipPlanLimit(unittest.TestCase):
    """A ship run that would calibrate more mutants than the limit stops at its
    plan, before the gate, and names the input that moved, unless the run is
    said to be meant (v0.6.0-dev.91.6: a record of another tool lay under
    proofs/, every one of the 673 claims had it as an input, and the release
    calibrated 1,253 mutants)."""

    def test_a_plan_of_too_many_mutants_is_refused_and_names_the_input_that_moved(self):
        release = load_release()
        self.assertEqual(release.SHIP_MUTANTS, 200)
        refused = release.too_many(ship_plan_text(673, 1253), meant=False)
        self.assertIn("1253 mutants", refused)
        self.assertIn("more than 200", refused)
        self.assertIn("673 claims: input `proofs:proofs/bounded.json` moved", refused)
        self.assertIn("--many-mutants", refused)
        self.assertNotIn("its claim is stale", refused, "that is no cause; the claim's own line names it")

    def test_the_limit_itself_and_a_run_that_is_meant_go_on(self):
        release = load_release()
        self.assertIsNone(release.too_many(ship_plan_text(3, 200), meant=False))
        self.assertIsNotNone(release.too_many(ship_plan_text(3, 201), meant=False))
        self.assertIsNone(release.too_many(ship_plan_text(673, 1253), meant=True))
        self.assertEqual(release.ship_plan(ship_plan_text(0, 0))[0], 0)

    def test_causes_are_counted_most_frequent_first_and_a_long_list_is_cut(self):
        release = load_release()
        text = ship_plan_text(3, 0)
        for n in (1, 2):
            text = text.replace(f"`claim{n}`: input `proofs:proofs/bounded.json` moved",
                                f"`claim{n}`: the claim's declaration changed")
        text = text.replace("mutants: 0 to run", "mutants: 208 to run").replace(
            "  reuse  mutant-kept",
            "\n".join([f"  run    m{n} (input `mutant:m{n}:definition` moved)" for n in range(7)]
                      + [f"  run    c{n} (its claim is stale)" for n in range(200)]
                      + ["  run    late (no recorded result)", "  reuse  mutant-kept"]))
        count, why = release.ship_plan(text)
        self.assertEqual(count, 208)
        self.assertEqual(why[:2], ["2 claims: the claim's declaration changed",
                                   "1 claim: input `proofs:proofs/bounded.json` moved"])
        self.assertIn("1 mutant: no recorded result", why)
        refused = release.too_many(text, meant=False)
        self.assertIn("1 mutant: input `mutant:m0:definition` moved", refused)
        self.assertIn("and 5 more", refused, "ten causes in all, five are printed")
        self.assertNotIn("mutant:m6:definition", refused)

    def test_a_plan_that_is_the_full_gate_says_why(self):
        release = load_release()
        text = ("ship plan for /repo (working tree; nothing is started or written)\n\n"
                "a real ship run would run the full gate (no recorded proofs/claims.json with inputs): "
                "673 claim(s), 1253 mutant(s)\n"
                + "".join(f"  run    m{n} (full gate)\n" for n in range(1253)) + "\nrefusals: none\n")
        refused = release.too_many(text, meant=False)
        self.assertIn("1253 mutants", refused)
        self.assertIn("the full gate: no recorded proofs/claims.json with inputs", refused)

    def claims(self, release, plan: str, many: bool) -> list[str]:
        """Run `claims` at the ship level on stand-ins; what it said, up to the moment the gate's own
        steps would begin."""
        said: list[str] = []
        release.sh = lambda *args, **_: "" if args[:2] == ("git", "status") else "12 sites"
        release.spent = lambda: []
        release.room = lambda step: None
        release.tauten_binary = lambda: "cargo-tauten"
        release.core_mutants = lambda level: "none"
        release.say = said.append

        def begun():
            raise RuntimeError("the gate's own steps began")
        release.at_risk = begun
        answer = subprocess.CompletedProcess([], 0, stdout=plan, stderr="")
        with mock.patch.object(release.subprocess, "run", return_value=answer):
            release.claims("ship", checked=False, many=many)
        return said

    def test_the_claims_step_stops_at_the_plan_before_the_gate(self):
        release = load_release()
        with self.assertRaises(SystemExit) as raised:
            self.claims(release, ship_plan_text(673, 1253), many=False)
        self.assertIn("673 claims: input `proofs:proofs/bounded.json` moved", str(raised.exception))
        self.assertIn("the gate was not started", str(raised.exception))
        # A plan under the limit, and one over it that is meant, go on to the gate's steps.
        for plan, many in ((ship_plan_text(3, 12), False), (ship_plan_text(673, 1253), True)):
            with self.assertRaises(RuntimeError) as went_on:
                self.claims(load_release(), plan, many=many)
            self.assertIn("the gate's own steps began", str(went_on.exception))

    def test_a_full_run_has_no_limit(self):
        release = load_release()
        release.sh = lambda *args, **_: "" if args[:2] == ("git", "status") else "1253 sites"
        release.spent = lambda: []
        release.room = lambda step: None
        release.tauten_binary = lambda: "cargo-tauten"
        release.core_mutants = lambda level: "all"
        release.say = lambda text: None

        def begun():
            raise RuntimeError("the gate's own steps began")
        release.at_risk = begun
        with self.assertRaises(RuntimeError):
            release.claims("full", checked=False)

    def test_the_flag_is_read_by_claims_and_passed_on_by_the_cut(self):
        release = load_release()
        seen = []
        release.claims = lambda level, checked=True, many=False: seen.append((level, checked, many))
        release.main(["claims", "--many-mutants"])
        release.main(["claims", "--no-preflight"])
        self.assertEqual(seen, [("ship", True, True), ("ship", False, False)])
        with self.assertRaises(SystemExit):
            release.main(["claims", "--many-mutants", "--many-mutants"])
        with tempfile.TemporaryDirectory() as tmp:
            def cut(**more):
                return cut_mod.Cut(root=Path(tmp), version="1.0.0-dev.2", out=Path(tmp) / "out", asset="a",
                                   site=Path(tmp) / "site", **more)
            self.assertEqual(cut_mod.claims_args(cut()), ["claims", "--no-preflight"])
            self.assertEqual(cut_mod.claims_args(cut(many_mutants=True)),
                             ["claims", "--no-preflight", "--many-mutants"])
            self.assertEqual(cut_mod.claims_args(cut(level="full")), ["claims", "--no-preflight", "--full"])
            made = []
            release.OUT = Path(tmp) / "out"
            with mock.patch.object(release.release_cut, "full_owed", return_value=None), \
                    mock.patch.object(release.release_cut, "full_note", return_value=None), \
                    mock.patch.object(release.release_cut, "default_refs", return_value=""), \
                    mock.patch.object(release.release_cut.Cut, "run", lambda self, plan: made.append(self) or 0):
                release.say = lambda text: None
                self.assertEqual(release.cut(["1.0.0-dev.2", "--many-mutants"]), 0)
                self.assertEqual(release.cut(["1.0.0-dev.2"]), 0)
            self.assertEqual([one.many_mutants for one in made], [True, False])


class Modules(unittest.TestCase):
    """A script that is only imported must not exit 0 when run (#1141)."""

    def test_a_module_run_directly_fails_and_names_the_entry_point(self):
        for script in sorted(HERE.glob("*.py")):
            guard = 'if __name__ == "__main__":'
            self.assertIn(guard, script.read_text(), f"{script.name} run directly would exit 0")
        entries = {"writfold_gate": "scripts/gate", "writfold_evidence": "scripts/gate",
                   "release_cut": "scripts/release", "release_preflight": "scripts/release"}
        for name, entry in entries.items():
            run = subprocess.run([sys.executable, "-B", str(HERE / f"{name}.py")],
                                 capture_output=True, text=True, check=False)
            self.assertNotEqual(run.returncode, 0, name)
            self.assertIn(f"run {entry}", run.stderr, name)


if __name__ == "__main__":
    unittest.main()

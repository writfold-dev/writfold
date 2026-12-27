#!/usr/bin/env python3
"""Tests for scripts/bounded (#1390): what a run records, what makes a
record stale, and what the check refuses, on a scratch tree with stand-ins
for java, docker and cargo. Nothing here runs TLC, Kani, loom or Docker.
Run by the quality gate: python3 scripts/test_bounded.py
"""
from __future__ import annotations

import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import re
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import bounded_checks as bounded  # noqa: E402
import bounded_reach as reach  # noqa: E402
import bounded_run as runner  # noqa: E402

MORE = re.compile(r"\b(proved|proven|verified)\b", re.I)
LATER, NEW = "Later" + ".tla", "New" + ".tla"  # written apart: the check reads this file for citations too
M = "KbWrite"  # a model's name that the real tree declares, so this file cites nothing new
MODEL = """---- MODULE M ----
VARIABLES x, y
Init == x = 0 /\\ y = 0
Step ==
  /\\ x < 3
  /\\ x' = x + 1
  /\\ y' = y
Rare ==
  /\\ x > 5
  /\\ y' = 9
AckedSurvive == x > 1 => y = 0
Other == x > 100 => y = 9
Next == Step \\/ Rare
Spec == Init /\\ [][Next]_<<x, y>>
====
"""
CONFIG = "SPECIFICATION Spec\n"
# What TLC prints with -coverage for MODEL when every action is taken, every part evaluated and both premises held once.
COVER = """The coverage statistics at 2026-01-01 00:00:00
<Init line 3, col 1 to line 3, col 4 of module KbWrite>: 1:1
  line 3, col 9 to line 3, col 22 of module KbWrite: 1
<Step line 4, col 1 to line 4, col 4 of module KbWrite>: 3:3
  line 5, col 6 to line 5, col 10 of module KbWrite: 4
  line 6, col 6 to line 6, col 15 of module KbWrite: 3
  line 7, col 6 to line 7, col 11 of module KbWrite: 3
<Rare line 8, col 1 to line 8, col 4 of module KbWrite>: 1:2
  line 9, col 6 to line 9, col 10 of module KbWrite: 4
  line 10, col 6 to line 10, col 11 of module KbWrite: 2
<AckedSurvive line 11, col 1 to line 11, col 12 of module KbWrite>
  line 11, col 17 to line 11, col 30 of module KbWrite: 4
  |line 11, col 17 to line 11, col 21 of module KbWrite: 4
  |line 11, col 26 to line 11, col 30 of module KbWrite: 2
<Other line 12, col 1 to line 12, col 5 of module KbWrite>
  line 12, col 10 to line 12, col 25 of module KbWrite: 4
  |line 12, col 10 to line 12, col 16 of module KbWrite: 4
  |line 12, col 21 to line 12, col 25 of module KbWrite: 1
End of statistics.
"""
NO_RARE = COVER.replace(">: 1:2", ">: 0:0").replace("col 10 of module KbWrite: 4\n  line 10, col 6 to line 10, col 11 of module KbWrite: 2",
                                                    "col 10 of module KbWrite: 0\n  line 10, col 6 to line 10, col 11 of module KbWrite: 0")
# TLC made no instance of Rare: it prints no row of it at all.
NO_ROW = COVER.split("<Rare line")[0] + "<AckedSurvive line" + COVER.split("<AckedSurvive line")[1]
NO_KEEP = COVER.replace("line 7, col 6 to line 7, col 11 of module KbWrite: 3", "line 7, col 6 to line 7, col 11 of module KbWrite: 0")
FLAT = COVER.replace("  |line 12, col 10 to line 12, col 16 of module KbWrite: 4\n  |line 12, col 21 to line 12, col 25 of module KbWrite: 1\n", "")
JAVA = r'''#!/usr/bin/env python3
import json, os, pathlib, sys, time
here = pathlib.Path(__file__).parent
config = sys.argv[sys.argv.index("-config") + 1]
with open(here / "calls.log", "a") as log:
    log.write(config + " " + ",".join(sorted(p for p in os.listdir(".") if p != "states")) + "\n")
with open(here / "asked.log", "a") as log:
    log.write(config + (" with coverage" if "-coverage" in sys.argv else " without") + "\n")
cover = json.loads((here / "cover.json").read_text())
say = json.loads((here / "say.json").read_text()).get(config, "ok")
if say == "hang":
    time.sleep(20)
if say == "ok":
    print("Model checking completed. No error has been found.")
    print("1,234 states generated, 617 distinct states found, 0 states left on queue.")
    print("The depth of the complete state graph search is 9.")
    if "-coverage" in sys.argv:
        print(cover.get(config, cover["else"]), end="")
    sys.exit(0)
if say == "left":
    print("Model checking completed. No error has been found.")
    print("10 states generated, 5 distinct states found, 2 states left on queue.")
    sys.exit(0)
if say == "temporal":
    print("Error: Temporal properties were violated.")
    sys.exit(13)
print(f"Error: Invariant {say} is violated.")
print("40 states generated, 20 distinct states found, 3 states left on queue.")
sys.exit(12)
'''
DOCKER = '#!/bin/sh\necho "docker $*" >> "$(dirname "$0")/calls.log"\necho " ** 0 of 31 failed"\necho "VERIFICATION:- SUCCESSFUL"\n'
CARGO = '#!/bin/sh\necho "cargo $*" >> "$(dirname "$0")/calls.log"\necho "test result: ok. 2 passed; 0 failed; 0 ignored"\n'
DECLARED = f'''version = 1
[limits]
fast = 2
slow = 2
[spec]
other = ["notes.txt"]
[cited]
planned = ["{LATER}"]
[[model]]
name = "{M}"
pass = ["{M}.cfg", "{M}.wide.cfg"]
slow = ["{M}.wide.cfg"]
[model.violates]
"{M}.mutant-NoLock.cfg" = "AckedSurvive"
[[kani]]
package = "thing"
harnesses = ["one_push", "pair_a", "pair_b"]
bound = "one push"
sources = ["crates/thing/src/intake.rs", "crates/thing/src/intake/bounded.rs"]
[[loom]]
package = "thing"
test = "queue::interleavings"
target = "lib"
scenarios = 2
bound = "two scenarios"
crates = ["loom"]
sources = ["crates/thing/src/queue.rs", "crates/thing/src/intake.rs", "crates/thing/src/intake/bounded.rs"]
'''
LOCK = '''[[package]]
name = "loom"
version = "0.7.2"
checksum = "aa"
dependencies = ["generator"]
[[package]]
name = "generator"
version = "0.8.1"
checksum = "bb"
[[package]]
name = "serde"
version = "1.0.0"
checksum = "cc"
[[package]]
name = "thing"
version = "0.1.0"
'''
HARNESSES = '''use super::{push, Queue};
#[cfg(kani)]
mod proofs {
    use super::*;
    #[kani::proof]
    #[kani::unwind(3)]
    fn one_push() { push(&mut Queue::default(), '{'); }
    macro_rules! pair {
        ($name:ident, $left:expr) => {
            #[kani::proof]
            fn $name() {
                push(&mut Queue::default(), $left);
            }
        };
    }
    pair!(pair_a, 'a');
    pair!(pair_b, 'b');
}
'''


class Tree(unittest.TestCase):
    """A scratch repository with one model, one Kani check and one loom check."""

    def setUp(self) -> None:
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        self.root = Path(holder.name) / "repo"
        self.bin = Path(holder.name) / "bin"
        self.bin.mkdir()
        for name, text in (("java", JAVA), ("docker", DOCKER), ("cargo", CARGO)):
            (self.bin / name).write_text(text)
            (self.bin / name).chmod(0o755)
        (self.bin / "jar").write_bytes(b"jar")
        self.say({f"{M}.mutant-NoLock.cfg": "AckedSurvive"})
        self.cover({})
        cache = Path(holder.name) / "cache"
        (cache / "kani-0.68.0/kani-0.68.0").mkdir(parents=True)
        pin = {"archive_sha256": hashlib.sha256(b"jar").hexdigest(), "url": "none"}
        self.write("toolchains.lock.json", json.dumps({"artifacts": [
            dict(pin, name="tlc", version="1.7.4"), dict(pin, name="kani", version="0.68.0 (nightly)"),
            dict(pin, name="loom", version="0.7.2")]}))
        self.write("bounded.toml", DECLARED)
        self.write("Cargo.lock", LOCK)
        self.write(f"spec/{M}.tla", MODEL)
        for name in ("", ".wide", ".mutant-NoLock"):
            self.write(f"spec/{M}{name}.cfg", "SPECIFICATION Spec\nINVARIANTS\n  AckedSurvive Other\nCHECK_DEADLOCK FALSE\n")
        self.write("spec/notes.txt", "a trace\n")
        self.write("docs/guide.md", f"The write is modelled in `spec/{M}.tla`.\n\n{LATER} is planned.\n")
        self.write("crates/thing/Cargo.toml", '[package]\nname = "thing"\n')
        self.write("crates/thing/src/lib.rs", "mod intake;\nmod queue;\nmod other;\n")
        self.write("crates/thing/src/other.rs", "pub fn helper() {}\n")
        self.write("crates/thing/src/intake.rs", "#[cfg(any(test, kani))]\nmod bounded;\npub struct Queue;\npub fn push() {}\n")
        self.write("crates/thing/src/intake/bounded.rs", HARNESSES)
        self.write("crates/thing/src/queue.rs", "#[cfg(loom)]\nuse loom::sync::Arc;\nuse crate::intake::Queue;\n"
                   "mod interleavings {\n    use super::*;\n}\n")
        self.env = {"BOUNDED_JAVA": str(self.bin / "java"), "BOUNDED_TLC_JAR": str(self.bin / "jar"),
                    "BOUNDED_CACHE": str(cache), "PATH": f"{self.bin}:{os.environ['PATH']}", "HOME": holder.name,
                    "BOUNDED_DISK_FLOOR_GIB": "0"}

    def write(self, path: str, text: str) -> None:
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)

    def say(self, what: dict) -> None:
        (self.bin / "say.json").write_text(json.dumps(what))

    def cover(self, what: dict) -> None:
        """What the stand-in for TLC prints as its coverage, by configuration; COVER for the others."""
        (self.bin / "cover.json").write_text(json.dumps(dict(what, **{"else": what.get("else", COVER)})))

    def calls(self) -> list[str]:
        log = self.bin / "calls.log"
        return log.read_text().splitlines() if log.exists() else []

    def go(self, *args: str, env: dict | None = None) -> tuple[int, str]:
        out = io.StringIO()
        with mock.patch.dict(os.environ, env or self.env, clear=True), \
                mock.patch.object(sys, "argv", ["bounded", "--root", str(self.root), *args]), \
                contextlib.redirect_stdout(out):
            code = runner.main()
        text = out.getvalue()
        self.assertIsNone(MORE.search(text), "a line that says more than bounded")
        return code, text

    def record(self) -> dict:
        return json.loads((self.root / "bounded.json").read_text())["runs"]

    def all_runs(self) -> None:
        code, text = self.go("run", "--all")
        self.assertEqual(code, 0, text)


class Runs(Tree):
    def test_a_full_run_records_every_run_and_the_check_passes(self) -> None:
        self.all_runs()
        runs = self.record()
        self.assertEqual(len(runs), 7)
        base = runs[f"tlc {M}.cfg"]
        self.assertEqual((base["result"], base["generated"], base["distinct"], base["depth"]), ("no error", 1234, 617, 9))
        self.assertEqual(runs[f"tlc {M}.mutant-NoLock.cfg"]["result"], "violates AckedSurvive")
        self.assertEqual(runs["kani thing one_push"]["checks"], 31)
        self.assertNotIn("log", base)
        self.assertTrue(any(call.startswith("docker run --rm --name writfold-bounded-one_push-") for call in self.calls()))
        self.assertEqual(runs["loom thing queue::interleavings"]["scenarios"], 2)
        self.assertEqual((runs[f"tlc {M}.wide.cfg"]["set"], base["set"], base["tool"]), ("slow", "fast", "tlc 1.7.4"))
        code, text = self.go("check")
        self.assertEqual(code, 0, text)
        self.assertIn("7 runs are recorded", text)
        self.assertIn(f"slow set: tlc {M}.wide.cfg was run on", text)

    def test_a_configuration_runs_beside_its_model_and_nothing_else(self) -> None:
        self.all_runs()
        self.assertIn(f"{M}.cfg {M}.cfg,{M}.tla", self.calls())

    def test_a_run_whose_inputs_did_not_change_is_not_run_again(self) -> None:
        self.all_runs()
        before = self.calls()
        code, text = self.go("run", "--all")
        self.assertEqual((code, self.calls()), (0, before))
        self.assertIn("0 of 0 runs said what they must, 7 were current", text)
        self.go("run", "--again", "--only", f"{M}.cfg")
        self.assertEqual(len(self.calls()), len(before) + 1)

    def test_an_edit_of_the_model_fails_the_check_by_name_until_it_is_run(self) -> None:
        self.all_runs()
        self.write(f"spec/{M}.tla", MODEL.replace("====", "\\* changed\n===="))
        code, text = self.go("check")
        self.assertEqual(code, 1)
        for config in (f"{M}.cfg", f"{M}.wide.cfg", f"{M}.mutant-NoLock.cfg"):
            self.assertIn(f"tlc {config}: recorded for other inputs", text)
        self.assertIn("1 files cite it", text)
        self.assertIn("`scripts/bounded run` and `scripts/bounded run --slow`", text)
        self.assertNotIn("kani thing", text)
        self.assertEqual(self.go("run")[0], 0)
        code, text = self.go("check")
        self.assertEqual(code, 1, "the slow run is still of the old model")
        self.assertIn(f"tlc {M}.wide.cfg: recorded for other inputs", text)
        self.assertEqual(self.go("run", "--slow")[0], 0)
        self.assertEqual(self.go("check")[0], 0)

    def test_a_mutant_that_passes_is_a_failure_and_leaves_no_record(self) -> None:
        self.all_runs()
        self.say({})
        code, text = self.go("run", "--again", "--only", "mutant")
        self.assertEqual(code, 1)
        self.assertIn(f"tlc {M}.mutant-NoLock.cfg: no error; it must say violates AckedSurvive "
                      f"(what the tool printed: target/bounded/tlc-{M}.mutant-NoLock.cfg.log)", text)
        self.assertIn("No error has been found", (self.root / f"target/bounded/tlc-{M}.mutant-NoLock.cfg.log").read_text())
        self.assertNotIn(f"tlc {M}.mutant-NoLock.cfg", self.record())
        code, text = self.go("check")
        self.assertEqual(code, 1)
        self.assertIn(f"tlc {M}.mutant-NoLock.cfg: not recorded", text)

    def test_a_mutant_that_violates_another_invariant_is_a_failure(self) -> None:
        self.say({f"{M}.mutant-NoLock.cfg": "Other"})
        code, text = self.go("run", "--only", "mutant")
        self.assertEqual(code, 1)
        self.assertIn("violates Other; it must say violates AckedSurvive", text)

    def test_a_run_that_stops_at_its_limit_or_leaves_states_is_no_pass(self) -> None:
        self.say({f"{M}.cfg": "hang", f"{M}.wide.cfg": "left", f"{M}.mutant-NoLock.cfg": "AckedSurvive"})
        code, text = self.go("run", "--all", "--tool", "tlc")
        self.assertEqual(code, 1)
        self.assertIn(f"tlc {M}.cfg: incomplete: stopped at its time limit; it must say no error", text)
        self.assertIn(f"tlc {M}.wide.cfg: failed:", text)
        self.assertEqual(list(self.record()), [f"tlc {M}.mutant-NoLock.cfg"])

    def test_a_run_is_stopped_before_the_disk_is_full_and_is_no_pass(self) -> None:
        self.say({f"{M}.cfg": "hang"})
        code, text = self.go("run", "--only", f"{M}.cfg", env=dict(self.env, BOUNDED_DISK_FLOOR_GIB=str(1 << 30)))
        self.assertEqual(code, 1)
        self.assertIn(f"tlc {M}.cfg: incomplete: stopped, the disk had less than {1 << 30} GiB free; it must say no error", text)
        self.assertEqual(self.record(), {})
        self.assertEqual([p.name for p in (self.root / "target/bounded").iterdir() if p.name.startswith("tlc-") and p.suffix != ".log"], [])

    def test_a_temporal_violation_takes_the_name_of_the_one_property_listed(self) -> None:
        self.write(f"spec/{M}.mutant-NoLock.cfg", "SPECIFICATION Spec\nPROPERTY AckedSurvive\n")
        self.say({f"{M}.mutant-NoLock.cfg": "temporal"})
        code, text = self.go("run", "--only", "mutant")
        self.assertEqual(code, 0, text)
        self.write(f"spec/{M}.mutant-NoLock.cfg", "SPECIFICATION Spec\nPROPERTIES AckedSurvive Other\n")
        code, text = self.go("run", "--only", "mutant")
        self.assertIn("violates a temporal property; it must say violates AckedSurvive", text)

    def test_a_missing_tool_is_said_and_is_no_pass(self) -> None:
        code, text = self.go("run", "--tool", "tlc", env=dict(self.env, BOUNDED_JAVA="", PATH=str(self.bin / "none")))
        self.assertEqual(code, 2)
        self.assertIn("tool missing: no java", text)
        (self.bin / "jar").write_bytes(b"another jar")
        code, text = self.go("run", "--tool", "tlc")
        self.assertEqual(code, 2)
        self.assertIn("is not the pinned tla2tools.jar", text)
        self.assertFalse((self.root / "bounded.json").exists())

    def test_the_slow_set_runs_only_when_asked_for(self) -> None:
        code, text = self.go("run")
        self.assertEqual(code, 0, text)
        self.assertNotIn(f"tlc {M}.wide.cfg", self.record())
        code, text = self.go("plan", "--slow")
        self.assertIn(f"would run tlc {M}.wide.cfg (never recorded)", text)
        self.assertIn("1 to run, 0 current", text)

    def test_two_runs_at_once_keep_each_others_lines(self) -> None:
        real = runner.run_tlc

        def tlc_while_loom_ends(*args, **more):
            if not any(call.startswith("cargo") for call in self.calls()):
                self.go("run", "--tool", "loom")
            return real(*args, **more)

        with mock.patch.object(runner, "run_tlc", tlc_while_loom_ends):
            code, text = self.go("run", "--tool", "tlc", "--jobs", "1")
        self.assertEqual(code, 0, text)
        self.assertEqual(sorted(self.record()), ["loom thing queue::interleavings", f"tlc {M}.cfg", f"tlc {M}.mutant-NoLock.cfg"])

    def test_a_run_that_is_no_longer_declared_leaves_the_record(self) -> None:
        self.all_runs()
        self.write("bounded.toml", DECLARED.replace(f', "{M}.wide.cfg"]', "]").replace(f'slow = ["{M}.wide.cfg"]\n', ""))
        (self.root / f"spec/{M}.wide.cfg").unlink()
        code, text = self.go("check")
        self.assertEqual(code, 1)
        self.assertIn(f"bounded.json has tlc {M}.wide.cfg, which bounded.toml does not declare", text)
        self.go("run")
        self.assertEqual(self.go("check")[0], 0)


class Stale(Tree):
    def test_a_changed_source_or_locked_crate_asks_for_its_runs_again(self) -> None:
        self.all_runs()
        self.write("Cargo.lock", LOCK.replace('checksum = "cc"', 'checksum = "dd"'))
        self.assertEqual(self.go("check")[0], 0, "serde is no crate of a check")
        self.write("Cargo.lock", LOCK.replace('checksum = "bb"', 'checksum = "dd"'))
        code, text = self.go("check")
        self.assertEqual(code, 1, "generator is a crate that loom depends on")
        self.assertIn("loom thing queue::interleavings: recorded for other inputs", text)
        self.assertNotIn("kani thing", text)
        self.write("Cargo.lock", LOCK)
        self.write("crates/thing/src/intake.rs", "#[cfg(any(test, kani))]\nmod bounded;\npub struct Queue;\npub fn push() { }\n")
        code, text = self.go("check")
        self.assertEqual(text.count("recorded for other inputs"), 4, text)

    def test_a_changed_pin_or_expectation_asks_for_the_run_again(self) -> None:
        self.all_runs()
        lock = json.loads((self.root / "toolchains.lock.json").read_text())
        lock["artifacts"][1]["version"] = "0.69.0"
        self.write("toolchains.lock.json", json.dumps(lock))
        code, text = self.go("check")
        self.assertEqual((code, text.count("kani thing"), text.count("recorded for other inputs")), (1, 3, 3))
        lock["artifacts"][1]["version"] = "0.68.0 (nightly)"
        self.write("toolchains.lock.json", json.dumps(lock))
        self.assertEqual(self.go("check")[0], 0)
        self.write("bounded.toml", DECLARED.replace('"AckedSurvive"', '"Other"'))
        code, text = self.go("check")
        self.assertEqual(code, 1)
        self.assertIn(f"tlc {M}.mutant-NoLock.cfg: recorded for other inputs", text)
        self.assertEqual(text.count("recorded for other inputs"), 1)
        self.write("bounded.toml", DECLARED.replace('bound = "one push"', 'bound = "two pushes"'))
        self.assertEqual(self.go("check")[1].count("recorded for other inputs"), 3, "a bound in other words is another claim")

    def test_a_line_edited_by_hand_to_the_new_digest_is_noticed(self) -> None:
        self.all_runs()
        self.write(f"spec/{M}.tla", "---- MODULE M ----\n\\* changed\n====\n")
        runs = bounded.declared(self.root)
        tools = bounded.tool_identities(self.root)
        record = bounded.read_record(self.root)
        for run in runs:
            record["runs"][run.key]["inputs"] = run.digest(self.root, tools)
        bounded.write_record(self.root, record)
        code, text = self.go("check")
        self.assertEqual(code, 1)
        self.assertIn(f"tlc {M}.cfg: its line in bounded.json is not as a run wrote it", text)
        self.assertEqual(self.go("plan")[1].count("would run"), 2, "and a run takes it for stale")

    def test_a_line_written_with_its_seal_computed_is_not_noticed(self) -> None:
        """The limit, said plainly: the seal is no secret. Only a run of the tool tells."""
        self.all_runs()
        self.write(f"spec/{M}.tla", "---- MODULE M ----\n\\* changed\n====\n")
        tools = bounded.tool_identities(self.root)
        record = bounded.read_record(self.root)
        for run in bounded.declared(self.root):
            entry = record["runs"][run.key]
            entry["inputs"] = run.digest(self.root, tools)
            entry["seal"] = bounded.seal(run.key, entry)
        bounded.write_record(self.root, record)
        self.assertEqual(self.go("check")[0], 0)


class Declared(Tree):
    def faults(self) -> str:
        code, text = self.go("check")
        self.assertEqual(code, 1, text)
        return text

    def test_a_configuration_that_names_no_invariant_is_refused(self) -> None:
        self.all_runs()
        self.write(f"spec/{M}.cfg", "SPECIFICATION Spec\nCONSTANTS\n  Max = 2\nCHECK_DEADLOCK FALSE\n")
        text = self.faults()
        self.assertIn(f"tlc {M}.cfg: the configuration names no invariant and no property, so a pass would say nothing", text)
        code, text = self.go("run")
        self.assertEqual(code, 1)
        self.assertIn("a pass would say nothing", text)
        self.assertEqual(len(self.record()), 7, "and nothing was run or recorded for it")

    def test_a_negative_must_name_what_its_configuration_lists(self) -> None:
        self.write("bounded.toml", DECLARED.replace('"AckedSurvive"', '"Safety"'))
        self.assertIn("must violate Safety, which the configuration does not name", self.faults())

    def test_a_file_under_spec_that_is_declared_nowhere_is_refused_with_what_to_add(self) -> None:
        self.all_runs()
        self.write(f"spec/{NEW}", "x")
        self.write(f"spec/{M}.probe-Late.cfg", "INVARIANT NoLate\n")
        self.write("spec/run.py", "x")
        (self.root / "spec/notes.txt").unlink()
        text = self.faults()
        self.assertIn(f'spec/{NEW} is a model that bounded.toml does not declare. Add:\n  [[model]]\n  name = "New"', text)
        self.assertIn(f'spec/{M}.probe-Late.cfg is a configuration that bounded.toml does not declare. '
                      f'Add it to the [[model]] named "{M}"', text)
        self.assertIn("spec/run.py is neither a model nor a configuration", text)
        self.assertIn("[spec] other lists notes.txt, which is not there", text)

    def test_a_declared_file_that_is_missing_is_refused(self) -> None:
        (self.root / f"spec/{M}.wide.cfg").unlink()
        (self.root / "crates/thing/src/queue.rs").unlink()
        text = self.faults()
        self.assertIn(f"tlc {M}.wide.cfg: spec/{M}.wide.cfg is not there", text)
        self.assertIn("loom thing queue::interleavings: crates/thing/src/queue.rs is not there", text)

    def test_a_kani_or_loom_site_that_no_check_declares_is_refused_with_what_to_add(self) -> None:
        self.all_runs()
        self.write("crates/thing/src/lex.rs", "#[cfg(kani)]\nmod proofs {\n    #[kani::proof]\n    fn lex_two() {}\n}\n")
        self.write("crates/thing/src/wake.rs", "#[cfg(loom)]\nuse loom::thread;\n")
        self.write("crates/thing/src/talk.rs", "// a comment about #[kani::proof] and cfg(loom) is no site\n")
        text = self.faults()
        self.assertIn('crates/thing/src/lex.rs has a Kani site and is a source of no check in bounded.toml. Add:\n'
                      '  [[kani]]\n  package = "thing"\n  harnesses = ["lex_two"]\n', text)
        self.assertIn('sources = ["crates/thing/src/lex.rs", "each file of the functions it calls"]', text)
        self.assertIn("crates/thing/src/wake.rs has a loom site", text)
        self.assertNotIn("talk.rs", text)

    def test_a_harness_in_a_source_must_be_declared_and_a_declared_one_must_be_there(self) -> None:
        self.write("crates/thing/src/intake/bounded.rs", HARNESSES.replace("pair!(pair_b, 'b');", "pair!(pair_c, 'c');"))
        text = self.faults()
        self.assertIn('kani thing: the harness pair_c is in the sources and not declared. Add "pair_c" to `harnesses`', text)
        self.assertIn("kani thing: the harness pair_b is declared and in none of its sources", text)

    def test_a_source_that_uses_a_file_or_a_crate_that_is_not_listed_is_refused(self) -> None:
        self.assertEqual(self.go("run", "--all")[0], 0, "the tree as it is uses nothing unlisted")
        self.write("crates/thing/src/intake.rs", "#[cfg(any(test, kani))]\nmod bounded;\nmod parts;\npub struct Queue;\n"
                   "pub fn push() { crate::other::helper(); serde::to(); }\n")
        self.write("crates/thing/src/intake/parts.rs", "")
        text = self.faults()
        for tool in ("kani", "loom"):
            self.assertIn(f'{tool} thing: crates/thing/src/intake.rs uses crates/thing/src/other.rs, which is not among its '
                          f'sources. Add "crates/thing/src/other.rs" to `sources`', text)
            self.assertIn(f"{tool} thing: crates/thing/src/intake.rs uses crates/thing/src/intake/parts.rs", text)
            self.assertIn(f"{tool} thing: crates/thing/src/intake.rs uses the crate serde", text)
        self.assertNotIn("lib.rs", text, "`super` inside an inline module is the file itself")

    def test_a_configuration_that_never_ended_has_no_record_and_a_document_must_say_so(self) -> None:
        self.all_runs()
        self.write(f"spec/{M}.huge.cfg", "SPECIFICATION Spec\nINVARIANTS\n  Other\n")
        self.assertIn(f"spec/{M}.huge.cfg is a configuration that bounded.toml does not declare", self.faults())
        never = f'slow = ["{M}.wide.cfg"]\nnever_ended = {{ "{M}.huge.cfg" = "60 million states in an hour" }}'
        self.write("bounded.toml", DECLARED.replace(f'slow = ["{M}.wide.cfg"]', never))
        code, text = self.go("check")
        self.assertEqual(code, 0, text)
        self.assertIn(f"no run of {M}.huge.cfg has ended, so nothing is claimed of it: 60 million states in an hour", text)
        self.assertEqual(self.go("run", "--all", "--again", "--only", "huge")[1].count("as it must"), 0)
        self.write("docs/guide.md", f"The write is modelled in `spec/{M}.tla`.\n\n`{M}.huge.cfg` checks more.\n\n{LATER} is planned.\n")
        self.assertIn(f"docs/guide.md cites {M}.huge.cfg, of which no run has ended", self.faults())
        self.write("docs/guide.md", f"The write is modelled in `spec/{M}.tla`.\n\n`{M}.huge.cfg` did not finish.\n\n{LATER} is planned.\n")
        self.assertEqual(self.go("check")[0], 0)
        self.write("bounded.toml", DECLARED.replace(f'slow = ["{M}.wide.cfg"]', never.replace("huge", "wide")))
        self.assertIn("is declared as a run and as one that never ended", self.go("check")[1])

    def test_a_document_cites_only_what_is_declared_and_says_planned_of_what_is_not_written(self) -> None:
        self.all_runs()
        absent, later = "Absent" + ".tla", LATER
        self.write("docs/guide.md", f"See `spec/{absent}` and `{M}.probe-Gone.cfg`.\n\nThe queue is in {later}.\n\n"
                   f"| {later} | planned |\n| {later} | checked |\n")
        text = self.faults()
        self.assertIn(f"docs/guide.md cites {absent}, and no such model is declared", text)
        self.assertIn(f"docs/guide.md cites {M}.probe-Gone.cfg, and no such configuration is declared", text)
        self.assertEqual(text.count(f"cites {later}, which is not written: say `planned`"), 1)
        self.write("docs/guide.md", "Nothing.\n")
        self.assertIn(f"[cited] planned lists {later}, which nothing cites", self.faults())


STEPS = '''/// The steps of a refresh.
pub fn refresh(rows: &mut Vec<u8>, pin: u8) -> bool {
    let held = lock(rows); // under the lock
    recheck(rows, pin) && held
}
pub fn helper() {}
pub struct Index;
impl Index {
    pub fn len(&self) -> usize { 0 }
}
pub struct Copy;
impl Copy {
    pub fn len(&self) -> usize { 1 }
}
'''
CODE = "crates/thing/src/other.rs"


class Tie(Tree):
    """A model that names its functions (#1473)."""

    def setUp(self) -> None:
        super().setUp()
        self.write(CODE, STEPS)
        self.tie(f'code = ["{CODE}::refresh", "{CODE}::Index::len"]\ntests = ["crates/thing/src/queue.rs"]')
        self.all_runs()

    def tie(self, lines: str) -> None:
        self.write("bounded.toml", DECLARED.replace("[model.violates]", lines + "\n[model.violates]"))

    def looks(self) -> list[dict]:
        return json.loads((self.root / "bounded.json").read_text()).get("looks", [])

    def test_a_named_function_fails_the_check_until_it_is_looked_at_with_a_reason(self) -> None:
        code, text = self.go("check")
        self.assertEqual(code, 1)
        self.assertIn(f'{M}: {CODE}::refresh was never looked at: `scripts/bounded look {M} --because', text)
        before = self.calls()
        code, text = self.go("look", M, "--because", "declared: the refresh locks, then rechecks, as the model's Lock and Recheck")
        self.assertEqual((code, self.calls()), (0, before), "a look starts no tool")
        self.assertIn("2 looks recorded", text)
        look = self.looks()[1]
        self.assertEqual((look["model"], look["function"], look["before"]), (M, f"{CODE}::refresh", None))
        self.assertEqual(look["because"], "declared: the refresh locks, then rechecks, as the model's Lock and Recheck")
        self.assertRegex(look["after"], "^sha256:[0-9a-f]{64}$")
        code, text = self.go("check")
        self.assertEqual(code, 0, text)
        self.assertEqual(self.go("run", "--all")[0], 0)
        self.assertEqual(len(self.looks()), 2, "a run keeps the looks")
        self.assertEqual(len(self.record()), 7, "and a look kept the runs")

    def test_a_change_of_comments_or_formatting_asks_for_nothing_and_a_change_of_tokens_does(self) -> None:
        self.go("look", M, "--because", "declared")
        self.write(CODE, STEPS.replace("/// The steps of a refresh.", "/// The steps.\n/* and more */")
                   .replace("(rows: &mut Vec<u8>, pin: u8)", "(\n    rows: &mut Vec<u8>,\n    pin: u8,\n)")
                   .replace(" // under the lock", "").replace("pub fn helper() {}", "pub fn helper() { let _ = 1; }"))
        code, text = self.go("check")
        self.assertEqual(code, 0, text)
        self.write(CODE, STEPS.replace("recheck(rows, pin) && held", "held && recheck(rows, pin)"))
        code, text = self.go("check")
        self.assertEqual(code, 1)
        self.assertIn(f"{M}: {CODE}::refresh changed since the look of", text)
        self.assertNotIn("Index::len", text)
        old = self.looks()[1]["after"]
        self.assertEqual(self.go("look", M, "--because", "the lock is tested first now; the model's order of steps is the same")[0], 0)
        looks = [look for look in self.looks() if look["function"].endswith("::refresh")]
        self.assertEqual((len(self.looks()), looks[1]["before"]), (3, old))
        self.assertNotEqual(looks[1]["after"], old)
        self.assertEqual(self.go("check")[0], 0)

    def test_an_empty_or_repeated_reason_is_refused(self) -> None:
        for reason in ("", "  \n "):
            code, text = self.go("look", M, "--because", reason)
            self.assertEqual(code, 2)
            self.assertIn("a look needs a reason", text)
        self.assertEqual(self.go("look", M, "--because", "Declared: read against the model")[0], 0)
        self.write(CODE, STEPS.replace("&& held", "|| held"))
        code, text = self.go("look", M, "--because", "declared:  read against the MODEL")
        self.assertEqual(code, 2)
        self.assertIn("that reason is the reason of an earlier look", text)
        self.assertEqual(len(self.looks()), 2)
        self.assertEqual(self.go("check")[0], 1)
        self.write(CODE, STEPS)
        code, text = self.go("look", M, "--because", "nothing changed")
        self.assertIn("nothing recorded", text)
        self.assertEqual(len(self.looks()), 2)

    def test_a_function_that_is_gone_or_named_twice_is_said(self) -> None:
        self.tie(f'code = ["{CODE}::refreshed", "{CODE}::len", "{CODE}::Copy::len", "crates/thing/src/gone.rs::f", "{CODE}"]\n'
                 f'tests = ["crates/thing/src/queue.rs::interleaved", "crates/thing/src/gone.rs"]')
        code, text = self.go("check")
        self.assertEqual(code, 1)
        self.assertIn(f"{M}: {CODE} has no function refreshed. If it was renamed or split", text)
        self.assertIn(f"{M}: {CODE} has 2 functions len: say which as Type::len", text)
        self.assertIn(f"{M}: {CODE}::Copy::len was never looked at", text)
        self.assertIn(f"{M}: crates/thing/src/gone.rs::f names no function of a file that is there", text)
        self.assertIn(f"{M}: {CODE} names no function of a file that is there", text)
        self.assertIn(f"{M}: crates/thing/src/queue.rs has no test interleaved", text)
        self.assertIn(f"{M}: its test crates/thing/src/gone.rs is not there", text)
        self.assertEqual(self.go("look", M, "--because", "declared")[0], 2, "nothing is recorded while a name is wrong")

    def test_a_method_is_told_from_another_types_method_of_the_same_name(self) -> None:
        self.go("look", M, "--because", "declared")
        self.write(CODE, STEPS.replace("usize { 1 }", "usize { 2 }"))
        self.assertEqual(self.go("check")[0], 0, "Copy::len is not named")
        self.write(CODE, STEPS.replace("usize { 0 }", "usize { 2 }"))
        self.assertIn(f"{M}: {CODE}::Index::len changed", self.go("check")[1])

    def test_models_without_a_tie_are_listed_and_a_tie_needs_a_test(self) -> None:
        self.write("bounded.toml", DECLARED)
        code, text = self.go("check")
        self.assertEqual(code, 0, text)
        self.assertIn(f"1 models name no code yet, so a change of their code asks nobody: {M}", text)
        self.tie('no_code = "a design that is not built"')
        code, text = self.go("check")
        self.assertEqual(code, 0, text)
        self.assertIn(f"1 models stand for no code, as declared: {M}", text)
        self.tie(f'code = ["{CODE}::helper"]')
        self.assertIn(f"{M}: names code and no test that holds it to that code", self.go("check")[1])
        self.tie(f'code = ["{CODE}::helper"]\ntests = ["{CODE}"]\nno_code = "x"')
        self.assertIn(f"{M}: names code and says `no_code`", self.go("check")[1])
        self.tie('code = []\ntests = ["x"]')
        self.assertIn(f"{M}: `code` is empty", self.go("check")[1])
        code, text = self.go("look", "Absent", "--because", "x")
        self.assertEqual(code, 2)


class Reach(Tree):
    """What a passing run never reached (#1530)."""

    def declare(self, lines: str) -> None:
        self.write("bounded.toml", DECLARED.replace("[[kani]]", lines + "\n[[kani]]", 1))

    def checked(self) -> tuple[int, str]:
        code, text = self.go("run", "--all", "--again")
        self.assertEqual(code, 0, text)
        return self.go("check")

    def test_a_passing_run_records_what_it_never_reached_and_a_negative_none(self) -> None:
        self.cover({f"{M}.cfg": FLAT.replace(">: 1:2", ">: 0:0").replace("col 11 of module KbWrite: 3", "col 11 of module KbWrite: 0")})
        self.all_runs()
        base, wide, mutant = (self.record()[f"tlc {M}{name}.cfg"] for name in ("", ".wide", ".mutant-NoLock"))
        self.assertEqual((base["idle"], base["unreached"], base["unshown"]),
                         (["Rare"], ["Step: y' = y"], ["Other: x > 100 => y = 9"]))
        self.assertEqual((wide["idle"], wide["unreached"], wide["unshown"]), ([], [], []))
        self.assertEqual((base["shown"], wide["shown"]), (["AckedSurvive: x > 1 => y = 0"], ["AckedSurvive: x > 1 => y = 0", "Other: x > 100 => y = 9"]))
        self.assertNotIn("idle", mutant)
        asked = (self.bin / "asked.log").read_text().splitlines()
        self.assertIn(f"{M}.cfg with coverage", asked)
        self.assertIn(f"{M}.mutant-NoLock.cfg without", asked)
        code, text = self.go("check")
        self.assertEqual(code, 1)
        self.assertIn(f"{M}.cfg never takes Rare, and bounded.toml does not say why", text)
        self.assertNotIn("no configuration that must pass", text, "the wide configuration reaches both")

    def test_a_part_no_passing_run_evaluates_fails_the_check_until_it_has_a_reason(self) -> None:
        self.cover({"else": NO_KEEP})
        code, text = self.checked()
        self.assertEqual(code, 1)
        self.assertIn(f"{M}: no configuration that must pass evaluates these parts", text)
        self.assertIn('    "Step: y\' = y",', text)
        self.declare(f'[model.unreached]\n"{reach.OWED}" = ["Step: y\' = y"]')
        self.assertIn("with no reason of their own", self.go("check")[1])
        self.declare('[model.unreached]\n" " = ["Step: y\' = y"]')
        self.assertEqual(self.go("check")[0], 1)
        self.declare('[model.unreached]\n"only the mutant Keep changes y" = ["Step: y\' = y"]')
        code, text = self.go("check")
        self.assertEqual(code, 0, text)
        self.assertIn("0 idle actions, 1 parts of actions, 0 premises", text)
        self.cover({f"{M}.wide.cfg": NO_KEEP})
        code, text = self.checked()
        self.assertEqual(code, 1)
        self.assertIn(f"{M}: the part Step: y' = y has a reason, and a configuration that must pass evaluates it", text)
        self.declare('[model.unreached]\n"a" = ["Step: y\' = y"]\n"b" = ["Step: y\' = y"]')
        code, text = self.go("check")
        self.assertEqual(code, 2)
        self.assertIn("gives two reasons for the part", text)

    def test_an_action_a_configuration_never_takes_is_declared_for_it_with_a_reason(self) -> None:
        self.cover({f"{M}.cfg": NO_RARE})
        code, text = self.checked()
        self.assertEqual(code, 1)
        line = f'"{M}.cfg" = {{ actions = ["Rare"], because = "{reach.OWED_IDLE}" }}'
        self.assertIn("  " + line, text)
        self.declare("[model.idle]\n" + line)
        self.assertIn(f"{M}.cfg: its idle actions have no reason", self.go("check")[1])
        self.declare("[model.idle]\n" + line.replace(reach.OWED_IDLE, "x never passes 3 here"))
        code, text = self.go("check")
        self.assertEqual(code, 0, text)
        self.assertNotIn("parts", text.split("is declared:")[0], "the parts of an idle action are not asked for one by one")
        self.cover({})
        code, text = self.checked()
        self.assertEqual(code, 1)
        self.assertIn(f"{M}.cfg is declared never to take Rare, and it takes it", text)
        self.declare(f'[model.idle]\n"{M}.mutant-NoLock.cfg" = {{ actions = ["Rare"], because = "x" }}')
        self.assertEqual(self.go("check")[0], 2)

    def test_a_part_is_asked_of_the_configurations_that_take_its_action(self) -> None:
        dim = COVER.replace("line 10, col 6 to line 10, col 11 of module KbWrite: 2", "line 10, col 6 to line 10, col 11 of module KbWrite: 0")
        self.cover({f"{M}.cfg": NO_RARE, f"{M}.wide.cfg": dim})
        self.declare(f'[model.idle]\n"{M}.cfg" = {{ actions = ["Rare"], because = "x never passes 3 here" }}')
        code, text = self.checked()
        self.assertEqual(code, 1)
        self.assertIn('    "Rare: y\' = 9",', text)

    def test_a_part_is_not_reached_by_a_configuration_that_has_no_instance_of_its_action(self) -> None:
        dim = COVER.replace("line 10, col 6 to line 10, col 11 of module KbWrite: 2", "line 10, col 6 to line 10, col 11 of module KbWrite: 0")
        self.cover({f"{M}.cfg": NO_ROW, f"{M}.wide.cfg": dim})
        code, text = self.checked()
        self.assertEqual(code, 1)
        self.assertEqual(self.record()[f"tlc {M}.cfg"]["idle"], ["Rare"])
        self.assertIn(f"{M}.cfg never takes Rare, and bounded.toml does not say why", text)
        self.assertIn('    "Rare: y\' = 9",', text)
        self.assertIn("  idle  taken  Rare", self.go("reach", M)[1])
        # In no passing configuration at all: each one is asked.
        self.cover({"else": NO_ROW})
        code, text = self.checked()
        self.assertEqual(code, 1)
        for name in ("", ".wide"):
            self.assertIn(f"{M}{name}.cfg never takes Rare, and bounded.toml does not say why", text)

    def test_a_configuration_whose_next_state_relation_is_not_found_has_no_record(self) -> None:
        self.all_runs()
        self.write(f"spec/{M}.tla", MODEL.replace("[][Next]_<<x, y>>", "TRUE"))
        code, text = self.go("run", "--only", f"{M}.cfg")
        self.assertEqual(code, 1)
        self.assertIn("incomplete: the next-state relation", text)
        self.assertNotIn(f"tlc {M}.cfg", self.record())

    def test_an_implication_whose_premise_no_passing_run_shows_is_declared(self) -> None:
        self.cover({"else": FLAT})
        code, text = self.checked()
        self.assertEqual(code, 1)
        line = '"Other: x > 100 => y = 9" = "no probe yet"'
        self.assertIn("no configuration that must pass shows the premise of this implication", text)
        self.assertIn("  " + line, text)
        self.declare("[model.premise]\n" + line)
        code, text = self.go("check")
        self.assertEqual(code, 0, text)
        self.assertIn(f"1 implications have a premise that no run shows to hold (no probe yet): {M}: Other", text)
        self.declare(f'[model.premise]\n"Other: x > 100 => y = 9" = "shown by {M}.probe-Absent.cfg"')
        code, text = self.go("check")
        self.assertEqual(code, 2)
        self.assertIn(f"{M}.probe-Absent.cfg, which is no run of {M}", text)
        self.declare(f'[model.premise]\n"Other: x > 100 => y = 9" = "shown by {M}.mutant-NoLock.cfg"')
        self.assertEqual(self.go("check")[0], 0)
        self.cover({f"{M}.cfg": FLAT})
        code, text = self.checked()
        self.assertEqual(code, 1)
        self.assertIn("the premise of Other: x > 100 => y = 9 is declared, and a configuration that must pass shows it", text)

    def test_a_configuration_that_does_not_check_an_invariant_shows_none_of_its_premises(self) -> None:
        self.write(f"spec/{M}.wide.cfg", "SPECIFICATION Spec\nINVARIANTS\n  AckedSurvive\nCHECK_DEADLOCK FALSE\n")
        self.cover({f"{M}.cfg": FLAT, f"{M}.wide.cfg": COVER.split("<Other")[0] + "End of statistics.\n"})
        code, text = self.checked()
        self.assertEqual(code, 1)
        self.assertIn('  "Other: x > 100 => y = 9" = "no probe yet"', text)
        self.assertIn("  flat  -      premise of Other: x > 100 => y = 9", self.go("reach", M)[1])

    def test_a_pass_without_coverage_is_no_record_and_an_old_line_is_run_again(self) -> None:
        self.all_runs()
        self.cover({f"{M}.cfg": ""})
        code, text = self.go("run", "--only", f"{M}.cfg", "--again")
        self.assertEqual(code, 1)
        self.assertIn("incomplete: TLC printed no coverage; it must say no error", text)
        self.assertNotIn(f"tlc {M}.cfg", self.record())
        self.cover({f"{M}.wide.cfg": NO_KEEP})
        code, text = self.checked()
        self.assertEqual(code, 0, text)
        record = json.loads((self.root / "bounded.json").read_text())
        entry = record["runs"][f"tlc {M}.cfg"]
        # A record of before the actions were read from the model (#1530) is one without its coverage.
        del entry["actions"]
        entry["seal"] = bounded.seal(f"tlc {M}.cfg", entry)
        bounded.write_record(self.root, record)
        self.assertIn(f"tlc {M}.cfg: recorded without its coverage", self.go("check")[1])
        for field in set(reach.FIELDS) - {"actions"}:
            del entry[field]
        entry["seal"] = bounded.seal(f"tlc {M}.cfg", entry)
        bounded.write_record(self.root, record)
        code, text = self.go("check")
        self.assertEqual(code, 1)
        self.assertIn(f"tlc {M}.cfg: recorded without its coverage", text)
        self.assertIn(f"1 models have a passing run without a record of its coverage, so what they never reach is not looked at: {M}", text)
        self.assertNotIn("no configuration that must pass", text, "nothing is concluded from a part of a model's runs")
        self.assertIn(f"would run tlc {M}.cfg", self.go("plan")[1])

    def test_the_table_shows_each_part_against_each_passing_configuration(self) -> None:
        self.cover({f"{M}.cfg": NO_RARE, f"{M}.wide.cfg": FLAT.replace("col 11 of module KbWrite: 3", "col 11 of module KbWrite: 0")})
        self.go("run", "--all")
        code, text = self.go("reach", M)
        self.assertEqual(code, 0, text)
        self.assertIn(f"{M}: 1 = base, 2 = wide", text)
        self.assertIn("  idle  taken  Rare", text)
        self.assertIn("  yes   no     Step: y' = y", text)
        self.assertIn("  shown flat   premise of Other: x > 100 => y = 9", text)
        self.assertEqual(self.go("reach", "Absent")[0], 2)


class Words(unittest.TestCase):
    def test_what_tlc_prints_as_coverage_is_read_as_what_was_never_reached(self) -> None:
        def read(text: str) -> dict:
            return reach.read(text, {M: MODEL}, M, CONFIG)
        self.assertIsNone(read("Model checking completed. No error has been found.\n"))
        self.assertEqual(read(COVER), {"idle": [], "unreached": [], "unshown": [], "actions": ["Rare", "Step"],
                                       "shown": ["AckedSurvive: x > 1 => y = 0", "Other: x > 100 => y = 9"]})
        self.assertEqual(read("an earlier one\n" + NO_KEEP + COVER)["unreached"], [], "the last coverage is the one read")
        self.assertEqual(read(COVER + NO_RARE)["idle"], ["Rare"], "and not the two together")
        # TLC counts an assignment under ENABLED as 0 while it evaluates its parts.
        parted = NO_KEEP.replace("col 11 of module KbWrite: 0\n", "col 11 of module KbWrite: 0\n  |line 7, col 11 to line 7, col 11 of module KbWrite: 3\n")
        self.assertEqual(read(parted)["unreached"], [])
        # The same text evaluated in another place of the action is not a part that was never evaluated.
        twice = NO_KEEP.replace("<Rare line", "  line 7, col 6 to line 7, col 11 of module KbWrite: 2\n<Rare line")
        self.assertEqual(read(twice)["unreached"], [])
        # Only the largest part is named, and the parts of an idle action are not.
        nested = NO_KEEP.replace("col 11 of module KbWrite: 0\n", "col 11 of module KbWrite: 0\n  |line 7, col 11 to line 7, col 11 of module KbWrite: 0\n")
        self.assertEqual(read(nested)["unreached"], ["Step: y' = y"])
        self.assertEqual((read(NO_RARE)["idle"], read(NO_RARE)["unreached"]), (["Rare"], []))
        # A consequent that was never evaluated, printed or not, is no premise shown.
        self.assertEqual(read(FLAT)["unshown"], ["Other: x > 100 => y = 9"])
        zero = COVER.replace("col 25 of module KbWrite: 1", "col 25 of module KbWrite: 0")
        self.assertEqual(read(zero)["unshown"], ["Other: x > 100 => y = 9"])
        # A part of the premise is no part of the consequent.
        premise = FLAT.replace("col 25 of module KbWrite: 4\n", "col 25 of module KbWrite: 4\n  |line 12, col 10 to line 12, col 16 of module KbWrite: 2\n")
        self.assertEqual(read(premise)["unshown"], ["Other: x > 100 => y = 9"])
        # An implication in the text of which TLC printed nothing is said.
        gone = COVER.split("<Other")[0] + "<Other line 12, col 1 to line 12, col 5 of module KbWrite>\nEnd of statistics.\n"
        self.assertEqual(read(gone)["unshown"], ["Other: x > 100 => y = 9 (TLC printed no part of it)"])
        # An implication in an operator that two invariants read is one implication, shown where either evaluates it.
        both = MODEL.replace("Other == x > 100 => y = 9", "Other == x > 100 => y = 9\nThird == Other")
        self.assertEqual(reach.read(COVER + "<Third line 13, col 1 to line 13, col 5 of module KbWrite>\n", {M: both}, M, CONFIG)["unshown"], [])
        self.assertEqual(reach.read(gone + "<Third line 13, col 1 to line 13, col 5 of module KbWrite>\n", {M: both}, M, CONFIG)["unshown"],
                         ["Other: x > 100 => y = 9 (TLC printed no part of it)"])
        # A list of implications is not one implication: what the second evaluates shows nothing of the first.
        listed = "---- MODULE M ----\nVARIABLES x, y\nBoth ==\n  /\\ x > 100 => y = 9\n  /\\ x > 1 => y = 0\nSpec == [][Both]_x\n====\n"
        printed = ("The coverage statistics at 2026-01-01 00:00:00\n<Both line 3, col 1 to line 3, col 4 of module KbWrite>\n"
                   "  line 4, col 3 to line 5, col 19 of module KbWrite: 4\n  |line 4, col 6 to line 4, col 21 of module KbWrite: 4\n"
                   "  |line 5, col 6 to line 5, col 19 of module KbWrite: 4\n  ||line 5, col 6 to line 5, col 10 of module KbWrite: 4\n"
                   "  ||line 5, col 15 to line 5, col 19 of module KbWrite: 2\nEnd of statistics.\n")
        both = reach.read(printed, {M: listed}, M, CONFIG)
        self.assertEqual((both["shown"], both["unshown"]), (["Both: x > 1 => y = 0"], ["Both: x > 100 => y = 9"]))
        # A quantifier's row is wider than the implication in it: the implication has its own name in every run,
        # whether TLC printed the row of the implication itself or not.
        wide = "---- MODULE M ----\nVARIABLES x, y\nBoth ==\n  \\E i \\in {1} :\n    /\\ x > i\n    /\\ x > 100 => y = 9\nSpec == [][Both]_x\n====\n"
        outer = ("The coverage statistics at 2026-01-01 00:00:00\n<Both line 3, col 1 to line 3, col 4 of module KbWrite>\n"
                 "  line 4, col 3 to line 6, col 23 of module KbWrite: 4\n")
        tight = outer + "  |line 6, col 8 to line 6, col 23 of module KbWrite: 4\n"
        part = "  ||line 6, col 19 to line 6, col 23 of module KbWrite: 2\n"
        for rows, shown in ((outer, False), (tight, False), (outer + part.replace("||", "|"), True), (tight + part, True)):
            got = reach.read(rows + "End of statistics.\n", {M: wide}, M, CONFIG)
            self.assertEqual((got["shown"], got["unshown"]), ((["Both: x > 100 => y = 9"], []) if shown else ([], ["Both: x > 100 => y = 9"])), rows)
        # Also where it goes on in the next line, and where another invariant reads it and prints less.
        longer = wide.replace("x > 100 => y = 9", "x > 100 =>\n         y = 9").replace("Spec ==", "Third == Both\nSpec ==")
        third = "<Third line 8, col 1 to line 8, col 5 of module KbWrite>\n  line 4, col 3 to line 7, col 14 of module KbWrite: 4\n"
        for rows in (outer.replace("line 6, col 23", "line 7, col 14"),
                     outer.replace("line 6, col 23", "line 7, col 14") + "  |line 6, col 8 to line 7, col 14 of module KbWrite: 4\n" + third):
            self.assertEqual(reach.read(rows + "End of statistics.\n", {M: longer}, M, CONFIG)["unshown"], ["Both: x > 100 => y = 9"], rows)
        self.assertEqual(reach.own_text(["Other == x > 100 =>", "  y = 9", "Next == Step"], 1), "x > 100 => y = 9")
        # A conjunction that TLC prints as one row was evaluated in each of its parts: the same part elsewhere is no new one.
        joined = "---- MODULE M ----\nVARIABLES x, y\nPick ==\n  IF x = 0\n    THEN x' = 1 /\\ y' = y\n    ELSE x' = 1 /\\ y' = 9\nSpec == [][Pick]_x\n====\n"
        rows = ("The coverage statistics at 2026-01-01 00:00:00\n<Pick line 3, col 1 to line 3, col 4 of module KbWrite>: 3:3\n"
                "  line 4, col 6 to line 4, col 10 of module KbWrite: 3\n  line 5, col 10 to line 5, col 25 of module KbWrite: 3\n"
                "  line 6, col 10 to line 6, col 15 of module KbWrite: 0\n  line 6, col 20 to line 6, col 25 of module KbWrite: 0\nEnd of statistics.\n")
        self.assertEqual(reach.read(rows, {M: joined}, M, CONFIG)["unreached"], ["Pick: y' = 9"])
        # Where TLC prints its parts, they speak for themselves.
        apart = rows.replace("col 25 of module KbWrite: 3\n", "col 25 of module KbWrite: 3\n  |line 5, col 20 to line 5, col 25 of module KbWrite: 0\n")
        self.assertEqual(reach.read(apart, {M: joined}, M, CONFIG)["unreached"], ["Pick: x' = 1", "Pick: y' = 9", "Pick: y' = y"])
        never = rows.replace("col 25 of module KbWrite: 3\n", "col 25 of module KbWrite: 0\n")
        self.assertEqual(reach.read(never, {M: joined}, M, CONFIG)["unreached"], ["Pick: x' = 1", "Pick: x' = 1 /\\ y' = y", "Pick: y' = 9"])
        self.assertEqual(reach.conjuncts("/\\ a = 1 /\\ b' = [b EXCEPT ![i] = x /\\ y] /\\ UNCHANGED <<c, d>>"),
                         ["a = 1", "b' = [b EXCEPT ![i] = x /\\ y]", "UNCHANGED <<c, d>>"])
        for other in ("a /\\ b => c", "a /\\ b \\/ c", "\\A x \\in S : p /\\ q", "IF a THEN b /\\ c ELSE d", "LET n == 1 IN a /\\ b", "a = 1"):
            self.assertEqual(reach.conjuncts(other), [], other)
        self.assertEqual(reach.premises("A == x => y \\* a => b\nB == (* c => d *) A /\\ (p <=> q)\nC == r => s\n", ["B"]), {(1, 8): "A"})
        self.assertEqual(reach.arrow("(a => b) /\\ c <=> d"), -1)
        self.assertEqual(reach.arrow("[a => b] /\\ c => d"), 14)

    def test_an_action_tlc_made_no_instance_of_is_one_the_run_never_took(self) -> None:
        def read(text: str, model: str = MODEL, config: str = CONFIG) -> dict:
            return reach.read(text, {M: model}, M, config)
        # No row at all: `\\E o \\in Operators : Rare` with no operator. Its parts are not named, as an idle action's are not.
        self.assertEqual((read(NO_ROW)["idle"], read(NO_ROW)["unreached"], read(NO_ROW)["actions"]), (["Rare"], [], ["Rare", "Step"]))
        # A part TLC could not take apart stands under the name of the definition it is written in, with its own place.
        inline = NO_ROW.replace("<AckedSurvive line", "<Next line 13, col 1 to line 13, col 4 of module KbWrite (13 17 13 20)>: 1:2\n<AckedSurvive line", 1)
        self.assertEqual(read(inline)["idle"], [])
        elsewhere = inline.replace("(13 17 13 20)", "(13 9 13 12)")
        self.assertEqual(read(elsewhere)["idle"], ["Rare"], "the row is of Step's place in Next")
        own = NO_ROW.replace("<Step line 4, col 1 to line 4, col 4 of module KbWrite>", "<Step line 4, col 1 to line 4, col 4 of module KbWrite (13 17 13 20)>")
        self.assertEqual(read(own)["idle"], ["Rare"], "a row of an action is of that action, whatever its text names")
        # The relation is found through the definitions the configuration's formula names, and through a group of actions.
        live = MODEL.replace("====", "Live == Spec /\\ WF_<<x, y>>(Next)\n====")
        self.assertEqual(read(NO_ROW, live, "SPECIFICATION Live\n")["idle"], ["Rare"])
        self.assertEqual(read(NO_ROW, MODEL.replace("[][Next]_", "[][Step]_"))["actions"], ["Step"])
        grouped = MODEL.replace("Next == Step \\/ Rare", "Group == \\E n \\in {} : Rare\nNext == Step \\/ Group")
        self.assertEqual(read(NO_ROW, grouped)["idle"], ["Rare"])
        # A list of actions that also says what stays is still a list.
        listed = MODEL.replace("Next == Step \\/ Rare", "Next ==\n  \\/ Step\n  \\/ Rare\n  \\/ UNCHANGED <<x, y>>")
        self.assertEqual(read(NO_ROW, listed)["actions"], ["Rare", "Step"])
        # What only reads is no action, and neither is a name in a comment.
        helper = MODEL.replace("Next == Step \\/ Rare", "RECURSIVE Sum(_)\nSum(n) == IF n = 0 THEN 0 ELSE Sum(n - 1)\n"
                               "Late == x' = 7 /\\ y' = y\nNext == Step \\/ (Sum(2) = 3 /\\ Rare) \\* \\/ Late")
        self.assertEqual(read(NO_ROW, helper)["actions"], ["Rare", "Step"])
        # An action may say only what stays.
        stays = MODEL.replace("  /\\ x > 5\n  /\\ y' = 9", "  /\\ x > 5\n  /\\ UNCHANGED <<x, y>>")
        self.assertEqual(read(NO_ROW, stays)["actions"], ["Rare", "Step"])
        # A configuration whose next-state relation is not found has no coverage that can be read.
        for model, config in ((MODEL, "INVARIANT Other\n"), (MODEL.replace("[][Next]_<<x, y>>", "TRUE"), CONFIG)):
            with self.assertRaises(reach.Unread) as said:
                read(COVER, model, config)
            self.assertIn("incomplete: the next-state relation", str(said.exception))
        self.assertEqual(read(COVER, MODEL.replace("[][Next]_<<x, y>>", "TRUE"), "INIT Init\nNEXT Next\n")["actions"], ["Rare", "Step"])

    def test_what_tlc_kani_and_loom_print_is_read_as_what_it_says(self) -> None:
        ok = "Model checking completed. No error has been found.\n2 states generated, 1 distinct states found, 0 states left on queue.\n"
        self.assertEqual(runner.read_tlc(ok, 0)["result"], "no error")
        self.assertNotEqual(runner.read_tlc(ok, 1)["result"], "no error")
        self.assertEqual(runner.read_tlc("Error: Action property SilentRecovery is violated.\n", 13)["result"],
                         "violates SilentRecovery")
        self.assertEqual(runner.read_tlc("Error: Deadlock reached.\n", 11)["result"], "failed: deadlock")
        self.assertEqual(runner.read_tlc("", 1)["result"], "failed: no output")
        self.assertEqual(runner.read_kani("VERIFICATION:- SUCCESSFUL\n", 0)["result"], "no error")
        self.assertEqual(runner.read_kani("VERIFICATION:- SUCCESSFUL\n", 1)["result"], "failed: VERIFICATION:- SUCCESSFUL")
        self.assertEqual(runner.read_kani("VERIFICATION:- FAILED\n", 1)["result"], "failed: Kani found a failing check")
        self.assertEqual(runner.read_kani("", 124)["result"], "incomplete: stopped at its time limit")
        self.assertEqual(runner.read_loom("test result: ok. 3 passed; 0 failed", 0, 4)["result"],
                         "failed: 3 scenarios ran, 4 are declared")
        self.assertEqual(runner.read_loom("test result: FAILED. 3 passed; 1 failed", 101, 4)["result"][:7], "failed:")

    def test_the_check_starts_no_process(self) -> None:
        for name in ("bounded_checks.py", "bounded_tie.py", "bounded_reach.py"):
            text = (HERE / name).read_text()
            for word in ("subprocess", "os.system", "os.exec", "import os"):
                self.assertNotIn(word, text)

    def test_the_script_and_the_declaration_never_say_more_than_bounded(self) -> None:
        for name in ("scripts/bounded_checks.py", "scripts/bounded_tie.py", "scripts/bounded_reach.py", "scripts/bounded_run.py",
                     "scripts/bounded", "bounded.toml"):
            found = MORE.search((HERE.parent / name).read_text())
            self.assertIsNone(found, f"{name} says {found.group(0) if found else ''}")


if __name__ == "__main__":
    unittest.main()

#!/usr/bin/env python3
"""Tests for laws/law_coverage.py (#206): each refusal on a small
fixture project. Run by the quality gate: python3 laws/test_law_coverage.py
"""
from __future__ import annotations

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import law_coverage  # noqa: E402

FILES = {
    "Extracted/WritfoldCore/Types.lean":
        "inductive k.Word where\n| A : k.Word\n\ninductive k.Other where\n| B : k.Other\n",
    "Extracted/WritfoldCore/K.lean":
        "def k.decide (x : Bool) : Result k.Word := do\n  ok k.Word.A\n\n"
        "def k.helper (x : Bool) : Result Bool := do\n  ok x\n\n"
        "def k.decide_loop (x : Bool) : Result Bool := do\n  ok x\n",
    "Writfold/Conform/Words.lean":
        "namespace Writfold.Core.Conform\n\ndef wordOf : k.Word → Calculus.Tri\n  | .A => .yes\n\n"
        "theorem wordOf_onto (t : Calculus.Tri) : True := trivial\n\nend Writfold.Core.Conform\n",
    "Writfold/Conform/Links.lean":
        "namespace Writfold.Core.Conform\n\n"
        "theorem decide_implements (x : Bool) :\n    k.decide x ⦃ w => wordOf w = Calculus.admit x ⦄ := by\n  sorry\n\n"
        "end Writfold.Core.Conform\n",
    "Calculus/Word.lean":
        "namespace Calculus\n\ntheorem admit_law (x : Bool) : admit x = admit x := rfl\n\nend Calculus\n",
    "Audit.lean":
        "def claims : List Name := [\n  ``Writfold.Core.Conform.decide_implements,\n]\n",
    "laws.toml":
        '[[word]]\ntype = "k.Word"\ncore = "Calculus.Tri"\nabstraction = "wordOf"\nonto = "wordOf_onto"\n\n'
        '[[local]]\ntype = "k.Other"\nwhy = "a fixture type"\n\n'
        '[[link]]\nfunction = "k.decide"\nimplements = "Calculus.admit"\n'
        'theorem = "Writfold.Core.Conform.decide_implements"\nlaws = ["Calculus.admit_law"]\n\n'
        '[[out]]\nfunction = "k.helper"\nwhy = "a fixture helper"\n',
}


class LawCoverage(unittest.TestCase):
    def project(self, **changes: str | None) -> Path:
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        for name, text in {**FILES, **changes}.items():
            if text is None:
                continue
            # The register sits in laws/ beside the proof tree (#361).
            path = root / ("laws" if name == "laws.toml" else "proofs") / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        return root / "proofs"

    def refused(self, needle: str, **changes: str | None) -> None:
        errors, _ = law_coverage.check(self.project(**changes))
        self.assertTrue(any(needle in e for e in errors), f"{needle!r} not in {errors}")

    def test_the_fixture_passes(self) -> None:
        errors, line = law_coverage.check(self.project())
        self.assertEqual(errors, [])
        self.assertEqual(line, "LAW_COVERAGE judged=1 declared_out=1 remainder=0 of 2")

    def test_a_new_function_with_no_entry(self) -> None:
        extra = FILES["Extracted/WritfoldCore/K.lean"] + "\ndef k.fresh (x : Bool) : Result Bool := do\n  ok x\n"
        self.refused("k.fresh: translated, but neither linked", **{"Extracted/WritfoldCore/K.lean": extra})

    def test_a_submodule_function_is_in_the_universe(self) -> None:
        # A Rust submodule's translation is a file of its own (#402).
        sub = {"Extracted/WritfoldCore/K/Sub.lean": "def k.sub.fresh (x : Bool) : Result Bool := do\n  ok x\n"}
        self.refused("k.sub.fresh: translated, but neither linked", **sub)
        types = {"Extracted/WritfoldCore/K/Sub/Types.lean": "def k.sub.T.read (x : Bool) : Result Bool := do\n  ok x\n"}
        errors, _ = law_coverage.check(self.project(**types))
        self.assertEqual(errors, [])

    def test_nothing_is_left_unaccounted(self) -> None:
        laws = FILES["laws.toml"].replace('[[out]]\nfunction = "k.helper"\nwhy = "a fixture helper"\n', "")
        self.refused("k.helper: translated, but neither linked nor declared out", **{"laws.toml": laws})
        self.refused("the backlog is closed", **{"unlinked.txt": "# entries: 1\nk.helper\n"})
        gone = FILES["laws.toml"] + '\n[[out]]\nfunction = "k.gone"\nwhy = "removed"\n'
        self.refused("not a translated function", **{"laws.toml": gone})

    def test_an_out_needs_a_reason(self) -> None:
        laws = FILES["laws.toml"].replace('why = "a fixture helper"', 'why = " "')
        self.refused("declared out without a reason", **{"laws.toml": laws})

    def test_named_arguments_are_not_the_end_of_a_statement(self) -> None:
        text = "theorem look : f (σ := Store κ ν) x = g (α := κ) x := by rfl"
        self.assertEqual(law_coverage.statement_of([text], 0).strip(),
                         "look : f (σ := Store κ ν) x = g (α := κ) x")

    def test_an_unlinked_law_is_not_a_function_exemption(self) -> None:
        row = '\n[[out]]\nlaw = "Calculus.admit_law"\nscope = "model only"\nwhy = "link pending"\n'
        audit = FILES["Audit.lean"].replace("\n]", "\n  ``Calculus.admit_law,\n]")
        linked = FILES["laws.toml"] + row
        unlinked = linked.replace('laws = ["Calculus.admit_law"]', 'laws = []')
        changes = {"laws.toml": unlinked, "Audit.lean": audit}
        self.assertEqual(law_coverage.check(self.project(**changes)), law_coverage.check(self.project()))
        self.refused("already linked", **{**changes, "laws.toml": linked})
        self.refused("not a required calculus theorem", **{"laws.toml": unlinked})
        self.refused("needs a scope", **{**changes, "laws.toml": unlinked.replace("model only", " ")})
        self.refused("exactly one", **{**changes, "laws.toml": unlinked + 'function = "k.helper"\n'})
        self.refused("neither linked", **{**changes, "laws.toml": unlinked.replace(
            '[[out]]\nfunction = "k.helper"\nwhy = "a fixture helper"\n', '')})

    def test_a_word_result_may_not_be_out(self) -> None:
        laws = FILES["laws.toml"] + '\n[[out]]\nfunction = "k.decide"\nwhy = "no"\n'
        self.refused("may not be declared out", **{"laws.toml": laws})

    def test_a_new_enum_needs_an_entry(self) -> None:
        types = FILES["Extracted/WritfoldCore/Types.lean"] + "\ninductive k.New where\n| C : k.New\n"
        self.refused("type k.New: neither", **{"Extracted/WritfoldCore/Types.lean": types})

    def test_a_link_must_name_its_operation_and_function(self) -> None:
        links = FILES["Writfold/Conform/Links.lean"].replace("Calculus.admit x", "true")
        self.refused("does not name Calculus.admit", **{"Writfold/Conform/Links.lean": links})
        links = FILES["Writfold/Conform/Links.lean"].replace("k.decide x", "k.helper x")
        self.refused("is not stated over k.decide", **{"Writfold/Conform/Links.lean": links})

    def test_a_kernel_that_does_not_run_names_its_issue(self) -> None:
        link = '[[link]]\nfunction = "k.decide"\n'
        marked = lambda keys: {"laws.toml": FILES["laws.toml"].replace(link, link + keys)}
        errors, _ = law_coverage.check(self.project(**marked("runs = false\nissue = 1692\n")))
        self.assertEqual(errors, [])
        self.refused("k.decide: `runs = false` needs the number of its issue", **marked("runs = false\n"))
        self.refused("k.decide: `runs = false` needs the number of its issue",
                     **marked('runs = false\nissue = "soon"\n'))
        self.refused("k.decide: `runs` is written only as `runs = false`", **marked("runs = true\n"))
        self.refused("k.decide: an `issue` belongs to a link with `runs = false`", **marked("issue = 1692\n"))

    def test_a_link_theorem_is_a_required_claim(self) -> None:
        self.refused("is not a required claim", **{"Audit.lean": "def claims : List Name := [\n]\n"})

    def test_a_law_must_be_a_calculus_theorem_about_the_operation(self) -> None:
        self.refused("is not a theorem under proofs/Calculus",
                     **{"Calculus/Word.lean": "namespace Calculus\nend Calculus\n"})
        self.refused("does not mention Calculus.admit",
                     **{"Calculus/Word.lean": "namespace Calculus\n\ntheorem admit_law : True := trivial\n\nend Calculus\n"})

    def test_an_abstraction_needs_its_onto_theorem(self) -> None:
        words = FILES["Writfold/Conform/Words.lean"].replace("theorem wordOf_onto", "theorem other")
        self.refused("no onto theorem", **{"Writfold/Conform/Words.lean": words})

    def test_a_life_must_be_defined_and_carried(self) -> None:
        laws = FILES["laws.toml"].replace('onto = "wordOf_onto"\n', 'onto = "wordOf_onto"\nlife = "Calculus.Life.fixture"\n')
        self.refused("is not defined under proofs/Calculus", **{"laws.toml": laws})
        self.refused("is carried by no [[sort]] row", **{"laws.toml": laws})
        calculus = FILES["Calculus/Word.lean"].replace("end Calculus", "def Life.fixture : Nat := 0\n\nend Calculus")
        carried = laws + '\n[[sort]]\nsort = "Calculus.Thing.run"\nschema = []\nlife = "Calculus.Life.fixture"\n'
        errors, _ = law_coverage.check(self.project(**{"laws.toml": carried, "Calculus/Word.lean": calculus}))
        self.assertEqual(errors, [])


ENTITY = "namespace Calculus\n\ninductive Thing where\n  | definition\n  | receipt | run\n  deriving DecidableEq\n\nend Calculus\n"
SORTS = ('\n[[sort]]\nsort = "Calculus.Thing.definition"\nschema = ["writfold-gate/1"]\n'
         '\n[[sort]]\nsort = "Calculus.Thing.run"\nschema = ["run"]\n'
         '\n[[sort]]\nout = ["writfold-fixture/2"]\nwhy = "a refused version"\n')
SOURCES = {
    "crates/k/src/gate.rs": 'const S: &str = "writfold-gate/1";\nconst T: &str = "writfold-fixture/2";\n',
    "crates/k/src/layout.rs": 'const KINDS: [(Kind, &str); 1] = [(Kind::Run, "run")];\n',
}


class NotRun(unittest.TestCase):
    """The page keeps a kernel that no program calls apart (#1692)."""
    LINKS = [
        {"function": "k.runs", "laws": ["L.both", "L.running"]},
        {"function": "k.waits", "runs": False, "issue": 7, "laws": ["L.both", "L.waiting"]},
    ]

    def test_a_law_names_its_running_kernels_apart(self) -> None:
        import laws_page
        self.assertEqual(laws_page.kernels_of(self.LINKS, "L.both"), (["k.runs"], [("k.waits", 7)]))
        self.assertEqual(laws_page.kernels_of(self.LINKS, "L.waiting"), ([], [("k.waits", 7)]))
        self.assertEqual(laws_page.kernels_of(self.LINKS, "L.running"), (["k.runs"], []))

    def test_only_a_law_no_running_kernel_carries_is_counted(self) -> None:
        import laws_page
        self.assertEqual(laws_page.not_run(self.LINKS), [("k.waits", 7, ["L.waiting"], ["L.both"])])
        self.assertEqual(laws_page.not_run(self.LINKS[:1]), [])


class SortCoverage(unittest.TestCase):
    def check(self, laws: str = SORTS, entity: str = ENTITY, **sources: str) -> tuple[list[str], str]:
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        files = {"laws/laws.toml": laws, "proofs/Calculus/Entity.lean": entity, **SOURCES, **sources}
        for name, text in files.items():
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        return law_coverage.sorts_check(root / "proofs", root)

    def refused(self, needle: str, **kw: str) -> None:
        errors, _ = self.check(**kw)
        self.assertTrue(any(needle in e for e in errors), f"{needle!r} not in {errors}")

    def test_the_fixture_passes(self) -> None:
        errors, line = self.check()
        self.assertEqual(errors, [])
        self.assertEqual(line, "SORT_COVERAGE judged=2 declared_out=1 remainder=0 of 3")

    def test_a_literal_with_no_row(self) -> None:
        extra = SOURCES["crates/k/src/gate.rs"] + 'const N: &str = "writfold-new/1";\n'
        for tree in ("apps", "crates", "tools"):
            self.refused("writfold-new/1: a schema or KB kind in no [[sort]] row", **{f"{tree}/k/src/gate.rs": extra})

    def test_a_row_naming_no_literal(self) -> None:
        self.refused("writfold-gone/1 is held by no source",
                     laws=SORTS + '\n[[sort]]\nsort = "Calculus.Thing.receipt"\nschema = ["writfold-gone/1"]\n')

    def test_a_sort_that_is_not_a_constructor(self) -> None:
        self.refused("not a constructor of Calculus.Thing",
                     laws=SORTS.replace("Calculus.Thing.run", "Calculus.Thing.ticket"))

    def test_twice_and_without_reason(self) -> None:
        self.refused("in more than one [[sort]] row",
                     laws=SORTS + '\n[[sort]]\nsort = "Calculus.Thing.receipt"\nschema = ["run"]\n')
        self.refused("declared out without a reason", laws=SORTS.replace('why = "a refused version"', 'why = " "'))


DEFAULT_THEOREMS = (
    "namespace Writfold.Core.K\n\n"
    "theorem absent_unchanged (x : Bool) : x = x := rfl\n\n"
    "theorem kept_unchanged (x : Bool) : x = x := rfl\n\n"
    "end Writfold.Core.K\n"
)
DEFAULTS = (
    '[[default]]\nkey = "k"\nwhere = "a gate"\nopen = ["absent"]\nsoak = []\n'
    'passes = "anything passes"\ntheorems = ["Writfold.Core.K.absent_unchanged"]\n\n'
    '[[default_out]]\ntheorem = "Writfold.Core.K.kept_unchanged"\nwhy = "a fact of the input"\n'
)


class DefaultCoverage(unittest.TestCase):
    """Rule 9 (#394): every absent-key theorem has a row or a reason."""

    def check(self, laws: str = DEFAULTS) -> tuple[list[str], str]:
        root = Path(self.enterContext(tempfile.TemporaryDirectory()))
        files = {"laws/laws.toml": laws, "proofs/Writfold/K.lean": DEFAULT_THEOREMS,
                 "proofs/Calculus/Word.lean": "namespace Calculus\nend Calculus\n"}
        for name, text in files.items():
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        return law_coverage.defaults_check(root / "proofs")

    def refused(self, needle: str, laws: str) -> None:
        errors, _ = self.check(laws)
        self.assertTrue(any(needle in e for e in errors), f"{needle!r} not in {errors}")

    def test_the_fixture_passes(self) -> None:
        errors, line = self.check()
        self.assertEqual(errors, [])
        self.assertEqual(line, "DEFAULT_COVERAGE rows=1 judged=1 declared_out=1 remainder=0 of 2")

    def test_an_absent_key_theorem_with_no_row(self) -> None:
        self.refused("kept_unchanged: an absent-key theorem in no [[default]] row",
                     DEFAULTS.split("[[default_out]]")[0])

    def test_a_row_naming_no_theorem_and_an_out_without_reason(self) -> None:
        self.refused("theorem Writfold.Core.K.gone is not under",
                     DEFAULTS.replace('"Writfold.Core.K.absent_unchanged"]',
                                      '"Writfold.Core.K.absent_unchanged", "Writfold.Core.K.gone"]'))
        self.refused("no reason", DEFAULTS.replace('why = "a fact of the input"', 'why = " "'))
        self.refused("neither open nor soak", DEFAULTS.replace('open = ["absent"]', "open = []"))


if __name__ == "__main__":
    unittest.main()

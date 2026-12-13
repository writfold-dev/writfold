"""Black-box runner tests and local span examples, not crawler conformance."""

import hashlib
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

RUNNER = Path(__file__).resolve().with_name("run.py")


class SpanVectorTests(unittest.TestCase):
    def test_normalize_span_examples(self):
        path = Path(__file__).with_name("span-vectors.json")
        vectors = json.loads(path.read_text(encoding="utf-8"))
        self.assertTrue(vectors)
        for case in vectors:
            with self.subTest(name=case["name"]):
                lines = (line.strip() for line in case["lines"])
                normalized = "\n".join(line for line in lines if line)
                self.assertEqual(normalized, case["normalized"])
                digest = hashlib.sha256(normalized.encode("utf-8")).hexdigest()
                self.assertEqual(digest[:16], case["span"])


class RunnerTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.cases = self.root / "cases"
        self.cases.mkdir()
        self.impl = self.root / "test program"

    def program(self, body):
        self.impl.write_text(
            "#!/usr/bin/env python3\nimport sys\nfrom pathlib import Path\n" + body
        )
        self.impl.chmod(0o700)

    def case(self, name):
        case = self.cases / name
        (case / "expected/out").mkdir(parents=True)
        (case / "expected/out/result").write_bytes(b"result\r\n")
        (case / "expected/exit.txt").write_bytes(b"2\n")
        (case / "config.toml").write_bytes(b"input A")
        (case / "world.json").write_bytes(b"input B")
        return case

    def invoke(self, status, *options):
        result = subprocess.run(
            [
                sys.executable,
                RUNNER,
                "--fixtures",
                "cases",
                "--impl",
                self.impl.name,
                *options,
            ],
            cwd=self.root,
            capture_output=True,
            text=True,
            timeout=10,
            check=False,
        )
        self.assertEqual(result.returncode, status, result.stdout + result.stderr)
        self.assertNotIn("Traceback", result.stderr)
        return result.stderr

    def test_isolated_copies_and_nonzero_expected_exit(self):
        for name in ("first", "second"):
            case = self.case(name)
            for tree in ("store.before", "expected/store"):
                (case / tree / "nested").mkdir(parents=True)
                (case / tree / "nested/seed").write_bytes(b"\x00\xff")
            (case / "expected/store/new").write_bytes(b"added")
        self.program(r"""
assert sys.argv[1:] == ['run', '--config', 'config.toml', '--world', 'world.json',
                        '--store', 'store', '--out', 'out']
with Path(__file__).with_name('workdirs').open('a') as log:
    print(Path.cwd(), file=log)
assert Path('config.toml').read_bytes() == b'input A'
assert Path('world.json').read_bytes() == b'input B'
assert Path('store/nested/seed').read_bytes() == b'\x00\xff'
Path('config.toml').unlink()
Path('world.json').unlink()
Path('store/new').write_bytes(b'added')
Path('out/result').write_bytes(b'result\r\n')
sys.exit(2)
""")
        self.invoke(0)
        workdirs = (self.root / "workdirs").read_text().splitlines()
        self.assertEqual(len(set(workdirs)), 2)
        for path in workdirs:
            self.assertFalse(Path(path).exists())
        for case in self.cases.iterdir():
            self.assertEqual((case / "config.toml").read_bytes(), b"input A")
            self.assertEqual((case / "world.json").read_bytes(), b"input B")
            self.assertFalse((case / "store.before/new").exists())

    def test_only_exit_differs(self):
        self.case("mismatch")
        (self.case("match") / "expected/exit.txt").write_bytes(b"0")
        self.program(r"Path('out/result').write_bytes(b'result\r\n')")
        self.assertEqual(self.invoke(1), "FAIL 'mismatch': exit: expected 2, got 0\n")

    def test_names_every_wrong_case_and_file(self):
        self.case("wrong exit")
        case = self.case("wrong files")
        (case / "expected/exit.txt").write_bytes(b"0")
        (case / "expected/store").mkdir()
        (case / "expected/store/data").write_bytes(b"\xff")
        (case / "expected/store/missing").touch()
        self.program(r"""
Path('out/result').write_bytes(b'result\n')
Path('out/.extra').touch()
Path('store/data').write_bytes(b'\xfe')
""")
        errors = self.invoke(1)
        self.assertIn("FAIL 'wrong exit': exit: expected 2, got 0", errors)
        self.assertIn("FAIL 'wrong exit': unexpected store/data", errors)
        for message in (
            "different bytes: out/result",
            "unexpected out/.extra",
            "different bytes: store/data",
            "missing store/missing",
        ):
            self.assertIn(f"FAIL 'wrong files': {message}", errors)

    def test_no_vacuous_success(self):
        self.program("sys.exit(2)")
        self.assertIn("no cases", self.invoke(2))
        self.case("no output")
        (self.case("no expectations") / "expected/out/result").unlink()
        (self.case("empty file") / "expected/out/result").write_bytes(b"")
        (self.case("bad exit") / "expected/exit.txt").write_bytes(b"-1")
        (self.case("no world") / "world.json").unlink()
        (self.case("unknown") / "store.befor").mkdir()
        errors = self.invoke(1)
        self.assertIn("FAIL 'no output': missing out/result", errors)
        for name in ("no expectations", "empty file"):
            self.assertIn(f"FAIL '{name}': expected/out must contain", errors)
        self.assertIn("FAIL 'bad exit': expected/exit.txt must contain", errors)
        self.assertIn("FAIL 'no world':", errors)
        self.assertIn("FAIL 'unknown': unexpected entries", errors)

    def test_rejects_links_and_special_files(self):
        (self.case("link") / "store.before").symlink_to(self.root)
        os.mkfifo(self.case("pipe") / "expected/out/fifo")
        self.case("output link")
        self.program("Path('out/result').symlink_to('../world.json')\nsys.exit(2)")
        errors = self.invoke(1)
        self.assertIn("FAIL 'link': expected a directory", errors)
        self.assertIn("FAIL 'pipe': expected a regular file", errors)
        self.assertIn("FAIL 'output link': expected a regular file", errors)

    def test_launch_failure_and_timeout(self):
        self.case("not run")
        self.assertIn("FAIL 'not run':", self.invoke(1))
        self.program("import time\ntime.sleep(60)")
        self.assertIn("timed out", self.invoke(1, "--timeout", "1"))


if __name__ == "__main__":
    unittest.main()

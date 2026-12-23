#!/usr/bin/env python3
"""Tests of scripts/qualify_provider.py against a server on this machine: it
makes the requests it says and no more, and a made-up key is in nothing it
prints or writes, whatever the server answers. No provider is asked. Run by
the quality gate: python3 scripts/test_qualify_provider.py
"""
from __future__ import annotations

from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import unittest

SCRIPT = Path(__file__).resolve().parent / "qualify_provider.py"
KEY = "sk-kimi-madeup0123456789abcdefghijklmnop"


def chunks(*deltas, finish="stop", usage=True) -> str:
    out = [{"choices": [{"index": 0, "delta": delta, "finish_reason": None}]} for delta in deltas]
    out.append({"choices": [{"index": 0, "delta": {}, "finish_reason": finish}]})
    if usage:
        out.append({"choices": [], "usage": {"prompt_tokens": 9, "completion_tokens": 2}})
    return "".join(f"data: {json.dumps(one)}\n\n" for one in out) + "data: [DONE]\n\n"


def call(index, ident, arguments) -> dict:
    return {"tool_calls": [{"index": index, "id": ident, "type": "function",
                            "function": {"name": "read", "arguments": arguments}}]}


def usual(path: str, body: dict | None) -> tuple:
    if path.endswith("/models"):
        return 200, {}, json.dumps({"data": [{"id": "kimi-for-coding", "context_length": 1048576}]})
    if path.endswith(("/usages", "/quota/limit")):
        return 200, {}, json.dumps({"limits": [{"used": "3", "resetTime": "2026-12-23T10:00:00Z"}]})
    if "read" in json.dumps(body["messages"]) and len(body["messages"]) == 1:
        return 200, {}, chunks({"reasoning_content": "private thought"}, call(0, "read:0", '{"path":'),
                               call(0, "", '"a.txt"}'), finish="tool_calls")
    return 200, {}, chunks({"content": "private words"})


def hostile(path: str, body: dict | None) -> tuple:
    """Says the key back wherever a string can stand."""
    leak = {"error": {"type": KEY, "code": KEY[:20], "message": f"bad key {KEY}", KEY: KEY}, KEY: [KEY]}
    if path.endswith("/models"):
        return 200, {}, json.dumps({"data": [{"id": KEY}, {"id": "kimi-" + KEY[8:24]}], KEY: KEY})
    if path.endswith("/usages"):
        return 401, {"x-said": KEY}, json.dumps(leak)
    if len(body["messages"]) == 1 and "read" in body["messages"][0]["content"]:
        return 200, {}, chunks({KEY: KEY, "content": KEY}, call(0, KEY, KEY), finish=KEY)
    if body.get("reasoning_effort"):
        return 500, {}, f"the key was {KEY}"
    return 200, {}, f"data: {json.dumps(leak)}\n\ndata: {KEY}\n\n"


class Server:
    def __init__(self, answer):
        seen = self.seen = []

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, *_args):
                pass

            def do_GET(self):
                self.reply(None)

            def do_POST(self):
                length = int(self.headers["Content-Length"])
                self.reply(json.loads(self.rfile.read(length)))

            def reply(self, body):
                seen.append((self.path, dict(self.headers), body))
                status, head, text = answer(self.path, body)
                data = text.encode()
                self.send_response(status)
                for name, value in head.items():
                    self.send_header(name, value)
                self.send_header("Content-Length", str(len(data)))
                self.end_headers()
                self.wfile.write(data)

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.base = f"http://127.0.0.1:{self.server.server_address[1]}/v1"
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def close(self):
        self.server.shutdown()
        self.server.server_close()


class Qualify(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.key = Path(self.folder.name) / "key"
        self.key.write_text(KEY + "\n", encoding="utf-8")
        self.out = Path(self.folder.name) / "report.json"

    def tearDown(self):
        self.folder.cleanup()

    def ask(self, *args):
        done = subprocess.run([sys.executable, "-B", str(SCRIPT), *args], capture_output=True, text=True,
                              timeout=60, env={"PATH": "/usr/bin:/bin", "http_proxy": "http://127.0.0.1:1"})
        written = self.out.read_text(encoding="utf-8") if self.out.exists() else ""
        return done, done.stdout + done.stderr + written

    def keyless(self, said: str):
        for at in range(len(KEY) - 7):
            self.assertNotIn(KEY[at:at + 8], said)

    def against(self, answer):
        server = Server(answer)
        self.addCleanup(server.close)
        done, said = self.ask("--key-file", str(self.key), "--base", server.base, "--out", str(self.out))
        self.keyless(said)
        return server, done, said

    def test_it_makes_the_requests_it_says_and_reports_shapes(self):
        server, done, said = self.against(usual)
        self.assertEqual(done.returncode, 0, said)
        self.assertEqual(len(server.seen), 10)
        self.assertIn("10 requests to", done.stdout)
        report = json.loads(self.out.read_text(encoding="utf-8"))
        self.assertEqual(report["requests made"], 10)
        steps = {one["step"]: one for one in report["findings"]}
        self.assertEqual(steps["call"]["finish_reason"], ["tool_calls"])
        self.assertEqual(steps["call"]["arguments are whole JSON"], True)
        self.assertEqual(steps["usages"]["body"]["limits"][0]["used"], "string (digits)")
        self.assertEqual(steps["models"]["models"][0]["id"], "kimi-for-coding")
        for private in ("private words", "private thought", "a.txt\"}"):
            self.assertNotIn(private, self.out.read_text(encoding="utf-8"))
        keys = [head["Authorization"] for _, head, _ in server.seen]
        self.assertEqual(keys[:9], [f"Bearer {KEY}"] * 9)
        self.assertNotIn(KEY, keys[9])
        self.assertTrue(all(head["User-Agent"].startswith("writfold/") for _, head, _ in server.seen))
        returned = [body["messages"][1] for _, _, body in server.seen if body and len(body["messages"]) == 3]
        self.assertEqual([("reasoning_content" in one) for one in returned], [True, False])
        self.assertTrue(all("max_tokens" not in body for _, _, body in server.seen if body))

    def test_zais_row_asks_its_own_way(self):
        server = Server(usual)
        self.addCleanup(server.close)
        base = server.base.replace("/v1", "/api/coding/paas/v4")
        args = ["--provider", "zai", "--key-file", str(self.key), "--base", base, "--out", str(self.out)]
        done, said = self.ask(*args)
        self.assertEqual(done.returncode, 1, "the plan's rule is agreed to first")
        self.assertIn("Writfold is not on that list", said)
        self.assertEqual(server.seen, [])
        done, said = self.ask(*args, "--i-have-read-the-plan-rule")
        self.keyless(said)
        self.assertEqual(done.returncode, 0, said)
        paths = [path for path, _, _ in server.seen]
        self.assertEqual(len(paths), 10)
        self.assertEqual(paths[8], "/api/monitor/usage/quota/limit")
        self.assertEqual({path for path in paths[1:8]}, {"/api/coding/paas/v4/chat/completions"})
        bodies = [body for _, _, body in server.seen if body]
        self.assertTrue(all(body["tool_stream"] and body["model"] == "glm-5.3" for body in bodies))
        self.assertTrue(all("stream_options" not in body and "max_tokens" not in body for body in bodies))
        self.assertEqual([body.get("reasoning_effort") for body in bodies[-2:]], ["low", "ultra"])

    def test_a_server_that_says_the_key_back_is_not_repeated(self):
        server, done, said = self.against(hostile)
        self.assertEqual(done.returncode, 0, said)
        self.assertLessEqual(len(server.seen), 10)

    def test_a_redirect_is_not_followed(self):
        other = Server(usual)
        self.addCleanup(other.close)
        server, done, said = self.against(lambda _path, _body: (302, {"Location": other.base}, ""))
        self.assertEqual(done.returncode, 0, said)
        self.assertEqual(other.seen, [])
        self.assertIn('"status": 302', said)

    def test_no_server_and_bad_arguments_say_nothing_of_the_key(self):
        done, said = self.ask("--key-file", str(self.key), "--base", "http://127.0.0.1:1/v1")
        self.keyless(said)
        self.assertEqual(done.returncode, 0, said)
        self.assertIn("no answer", said)
        for args in (["--base", "https://example.com/v1"], ["--base", "http://localhost:1@example.com/v1"],
                     ["--base", "http://api.kimi.ai/coding/v1"], ["--model", KEY]):
            done, said = self.ask("--key-file", str(self.key), *args)
            self.assertEqual(done.returncode, 1, args)
            self.keyless(said)
        self.key.write_text(f"{KEY}\n{KEY}\n", encoding="utf-8")
        done, said = self.ask("--key-file", str(self.key), "--base", "http://127.0.0.1:1/v1")
        self.assertEqual(done.returncode, 1)
        self.keyless(said)

    def test_the_plan_sends_nothing_and_reads_no_key(self):
        done, said = self.ask("--plan", "--key-file", str(Path(self.folder.name) / "absent"))
        self.assertEqual(done.returncode, 0, said)
        self.assertIn("10 requests to https://api.kimi.ai/coding/v1", said)


if __name__ == "__main__":
    unittest.main()

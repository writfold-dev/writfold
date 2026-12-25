#!/usr/bin/env python3
"""The plugin's PreToolUse command in a real Claude Code (#1344).

    python3 scripts/plugin_hooks_try.py [CLAUDE...]

Run by hand before a release that touches `plugins/writfold`. Each CLAUDE is
a Claude Code binary already on this machine (default: `claude` on PATH);
nothing is downloaded. No sign-in and no real settings: each run has a new
HOME and repository, a key that is none, and a stand-in for the Messages API
on 127.0.0.1 that asks for one `touch`. `writfold` is a stand-in script that
answers, ends without a decision, or is not there. A row says whether the
`touch` ran; the command exits 1 when a row is not as expected.
"""
from __future__ import annotations

from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import threading

PLUGIN = Path(__file__).resolve().parents[1] / "plugins" / "writfold"
# What the stand-in `writfold` does at `pre-tool-use`; None: it is not on PATH.
BEHAVIOURS = {"answers": "exit 0", "crashes": "exit 101", "is killed": "kill -9 $$",
              "hangs": "exec sleep 30", "is missing": None}
POSTURES = ("open", "ask", "deny")


def expected_to_run(behaviour: str, posture: str) -> bool:
    """Under `ask` there is nobody to ask here, so the call does not run."""
    return behaviour == "answers" or posture == "open"


class Api(BaseHTTPRequestHandler):
    """One Bash call, then "done". The server holds the command and what came back."""

    def log_message(self, *args) -> None:
        pass

    def do_HEAD(self) -> None:
        self.send_response(200)
        self.end_headers()

    def do_POST(self) -> None:
        body = json.loads(self.rfile.read(int(self.headers.get("content-length", 0))) or b"{}")
        results = [block for message in body.get("messages", []) if isinstance(message.get("content"), list)
                   for block in message["content"] if block.get("type") == "tool_result"]
        self.server.told += results
        asks = any(tool.get("name") == "Bash" for tool in body.get("tools", [])) and not results
        if asks:
            block = {"type": "tool_use", "id": "toolu_1", "name": "Bash", "input": {}}
            delta = {"type": "input_json_delta", "partial_json": json.dumps({"command": self.server.command})}
        else:
            block = {"type": "text", "text": ""}
            delta = {"type": "text_delta", "text": "done"}
        stop = "tool_use" if asks else "end_turn"
        message = {"id": "msg_1", "type": "message", "role": "assistant", "model": body.get("model"), "content": [],
                   "stop_reason": None, "stop_sequence": None, "usage": {"input_tokens": 1, "output_tokens": 1}}
        if not body.get("stream"):
            return self.answer("application/json", json.dumps(dict(
                message, content=[{"type": "text", "text": "ok"}], stop_reason="end_turn", input_tokens=1)))
        events = [("message_start", {"message": message}),
                  ("content_block_start", {"index": 0, "content_block": block}),
                  ("content_block_delta", {"index": 0, "delta": delta}),
                  ("content_block_stop", {"index": 0}),
                  ("message_delta", {"delta": {"stop_reason": stop, "stop_sequence": None},
                                     "usage": {"output_tokens": 1}}),
                  ("message_stop", {})]
        self.answer("text/event-stream", "".join(
            f"event: {kind}\ndata: {json.dumps(dict(data, type=kind))}\n\n" for kind, data in events))

    def answer(self, kind: str, text: str) -> None:
        data = text.encode()
        self.send_response(200)
        self.send_header("content-type", kind)
        self.send_header("content-length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


def one(claude: str, server: ThreadingHTTPServer, behaviour: str, posture: str) -> tuple[bool, str]:
    """Whether the call ran, and what the model was told about it."""
    with tempfile.TemporaryDirectory(prefix="writfold-try-") as scratch:
        base = Path(scratch).resolve()
        home, repo, tools = base / "home", base / "repo", base / "bin"
        for folder in (home / ".claude", repo, tools):
            folder.mkdir(parents=True)
        subprocess.run(["git", "init", "-q", str(repo)], check=True)
        if (script := BEHAVIOURS[behaviour]) is not None:
            (tools / "writfold").write_text(
                f'#!/bin/sh\ncase "$*" in *" pre-tool-use") {script};; esac\n')
            (tools / "writfold").chmod(0o755)
        # The operator's posture setting, as `/plugin` stores it.
        (home / ".claude" / "settings.json").write_text(
            json.dumps({"pluginConfigs": {"writfold@inline": {"options": {"posture": posture}}}}))
        marker = repo / "ran"
        server.command, server.told = f"touch {marker}", []
        env = {"HOME": str(home), "PATH": f"{tools}:/usr/bin:/bin",
               "ANTHROPIC_BASE_URL": f"http://127.0.0.1:{server.server_port}",
               "ANTHROPIC_API_KEY": "not-a-key", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1",
               "DISABLE_AUTOUPDATER": "1", "TERM": "dumb"}
        subprocess.run([claude, "-p", "go", "--plugin-dir", str(PLUGIN), "--allowedTools", "Bash(touch:*)"],
                       cwd=repo, env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=120, check=False)
        if not server.told:
            raise SystemExit(f"plugin_hooks_try: {claude} made no tool call; nothing was tried")
        return marker.exists(), str(server.told[-1].get("content"))


def main(argv: list[str]) -> int:
    if any(word.startswith("-") for word in argv):
        raise SystemExit(__doc__)
    claudes = argv or [shutil.which("claude") or ""]
    if not all(claudes) or shutil.which("writfold", path="/usr/bin:/bin"):
        raise SystemExit("plugin_hooks_try: needs a claude binary, and no writfold in /usr/bin or /bin")
    server = ThreadingHTTPServer(("127.0.0.1", 0), Api)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    wrong = 0
    try:
        for claude in claudes:
            claude = os.path.realpath(claude)
            version = subprocess.run([claude, "--version"], capture_output=True, text=True, check=True).stdout.strip()
            print(f"{version} ({claude})")
            for behaviour in BEHAVIOURS:
                for posture in POSTURES:
                    ran, told = one(claude, server, behaviour, posture)
                    good = ran == expected_to_run(behaviour, posture)
                    wrong += not good
                    said = told[told.rfind("Writfold guard"):][:110] if "Writfold guard" in told else ""
                    print(f"  {'ok  ' if good else 'WRONG'} writfold {behaviour:<10} {posture:<5} "
                          f"call {'ran' if ran else 'did not run'}  {said}")
    finally:
        server.shutdown()
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))

"""A tiny MCP server over stdio, for the host's publish tests (#469).

    fake_mcp.py MODE RECORD

MODE: good (answers, and writes the `text` argument it was given to RECORD),
slow (answers after 15 minutes), big (answers with far more than the cap), exit
(leaves after initialize), env (answers with the names of its environment),
fail (the tool reports isError).
"""
import json
import os
import sys
import time

mode, record = sys.argv[1], sys.argv[2]


def send(value):
    sys.stdout.write(json.dumps(value) + "\n")
    sys.stdout.flush()


for line in sys.stdin:
    message = json.loads(line)
    method, ident = message.get("method"), message.get("id")
    if method == "initialize":
        send({"jsonrpc": "2.0", "id": ident, "result": {
            "protocolVersion": "2025-06-18", "capabilities": {"tools": {}},
            "serverInfo": {"name": "fake", "version": "0"}}})
        if mode == "exit":
            sys.exit(0)
    elif method == "tools/call":
        args = message["params"]["arguments"]
        with open(record, "wb") as out:
            out.write(args.get("text", "").encode("utf-8"))
        if mode == "slow":
            time.sleep(900)
        text = "posted"
        if mode == "big":
            text = "x" * 500000
        if mode == "env":
            # Python itself adds LC_CTYPE when it starts.
            text = ",".join(sorted(k for k in os.environ if k != "LC_CTYPE"))
        send({"jsonrpc": "2.0", "id": ident, "result": {
            "content": [{"type": "text", "text": text}],
            "isError": mode == "fail"}})

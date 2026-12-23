#!/usr/bin/env python3
"""Qualify a Chat Completions provider by hand, once, with a real key (#1122).

    python3 scripts/qualify_provider.py --plan
    python3 scripts/qualify_provider.py --key-file FILE [--out REPORT]

It makes the requests it lists, no more and each once, and writes a report of
statuses, field names and shapes. The key is read from the file, held in
memory and sent in the Authorization header to the provider's own address:
never printed, never written, no redirect followed, no proxy used. The report
holds no key, no header, no account id and none of the provider's prose.

Standard library only, so what it sends is what this file says.
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

ROOT = Path(__file__).resolve().parent.parent

PROVIDERS = {
    "kimi": {
        # The international site. https://www.kimi.com/code/docs/en/third-party-tools/codex.html
        "base": "https://api.kimi.ai/coding/v1",
        # The one model every plan has.
        "model": "kimi-for-coding",
        "effort_taken": "low",
        "effort_refused": "medium",
        "extra": {"stream_options": {"include_usage": True}},
        # Under the base. Undocumented.
        "usages": "/usages",
    },
    "zai": {
        # The Coding Plan's address. https://docs.z.ai/devpack/quick-start
        "base": "https://api.z.ai/api/coding/paas/v4",
        "model": "glm-5.3",
        "effort_taken": "low",
        "effort_refused": "ultra",
        # https://docs.z.ai/api-reference/llm/chat-completion: arguments are
        # streamed only when asked, no stream_options is documented.
        "extra": {"tool_stream": True, "thinking": {"type": "enabled", "clear_thinking": False}},
        # On the host, not under the base. Undocumented.
        "usages": "//api/monitor/usage/quota/limit",
        # https://docs.z.ai/devpack/usage-policy
        "notice": "Z.ai limits the Coding Plan to the tools it lists. Writfold is not on that list, and Z.ai says "
                  "use in other tools may restrict the plan's benefits. It is your account and your decision.",
    },
}

# Values that are safe to repeat: protocol words and codes, never prose or ids.
WORD = re.compile(r"(?:[A-Za-z_.\-]{1,48}|\d{1,5})")
FIELD = re.compile(r"[A-Za-z_][A-Za-z_\-]{0,40}\d{0,2}")
MODEL = re.compile(r"(?:k\d|kimi|glm|moonshot)[a-z0-9.\-]{0,40}")

TOOL = {
    "type": "function",
    "function": {
        "name": "read",
        "description": "Read a file.",
        "parameters": {"type": "object", "properties": {"path": {"type": "string"}},
                       "required": ["path"], "additionalProperties": False},
    },
}

# The requests, in order, and the question of the table of `to check` facts
# each answers.
STEPS = [
    ("models", "is there a list of models, and what does it say of each"),
    ("answer", "a short answer: finish_reason, usage in the stream, whether max_tokens is needed"),
    ("call", "one tool call: the pieces, their index and id, reasoning beside them"),
    ("result", "its result, with the reasoning returned"),
    ("result-bare", "the same result without the reasoning: must it be returned"),
    ("two-calls", "two calls at once"),
    ("effort", "an effort the model is documented to take"),
    ("effort-other", "an effort it is not documented to take"),
    ("usages", "the plan's usage read, which is undocumented"),
    ("wrong-key", "what a wrong key is answered"),
]


class Stop(Exception):
    """A refusal to go on, with words that are our own."""


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *_args, **_kwargs):
        return None


class Asker:
    """Sends at most `most` requests to one base address."""

    def __init__(self, base: str, key: str, agent: str, most: int):
        self.base, self.key, self.agent, self.most, self.made = base, key, agent, most, 0
        # No proxy from the environment: the key goes to the address and nowhere else.
        self.opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())

    def send(self, path: str, body: dict | None = None, key: str | None = None) -> tuple[int | None, str, str]:
        """The status, the body and, where there is no status, the kind of failure.
        A path with two slashes is from the base's host, else under the base."""
        if self.made >= self.most:
            raise Stop(f"the {self.most} requests are made")
        self.made += 1
        data = None if body is None else json.dumps(body).encode()
        address = self.base + path
        if path.startswith("//"):
            url = urllib.parse.urlsplit(self.base)
            address = f"{url.scheme}://{url.netloc}{path[1:]}"
        request = urllib.request.Request(address, data=data)
        request.add_header("User-Agent", self.agent)
        # Unredirected: a header that is never carried to another address.
        request.add_unredirected_header("Authorization", "Bearer " + (key or self.key))
        if data is not None:
            request.add_header("Content-Type", "application/json")
        try:
            with self.opener.open(request, timeout=90) as answer:
                return answer.status, answer.read(1 << 20).decode("utf-8", "replace"), ""
        except urllib.error.HTTPError as error:
            try:
                text = error.read(1 << 16).decode("utf-8", "replace")
            except Exception:  # noqa: BLE001 - the status is what matters
                text = ""
            return error.code, text, ""
        except Exception as error:  # noqa: BLE001 - its words may hold anything
            return None, "", type(error).__name__


class Clean:
    """What of the provider's strings may be written down."""

    def __init__(self, key: str):
        self.key = key

    def leaks(self, text: str) -> bool:
        """Whether `text` holds eight characters in a row of the key."""
        key = self.key
        return any(key[at:at + 8] in text for at in range(max(1, len(key) - 7)))

    def kept(self, value: object, pattern: re.Pattern, other: str) -> str:
        if isinstance(value, int) and not isinstance(value, bool):
            value = str(value)
        if isinstance(value, str) and pattern.fullmatch(value) and not self.leaks(value):
            return value
        return other

    def word(self, value: object) -> str | None:
        return None if value is None else self.kept(value, WORD, "<other>")

    def shape(self, value: object, depth: int = 0) -> object:
        """The field names and types of `value`, no value of it."""
        if isinstance(value, dict):
            if depth > 6:
                return "object"
            return {self.kept(name, FIELD, "<other field>"): self.shape(inner, depth + 1)
                    for name, inner in value.items()}
        if isinstance(value, list):
            return [self.shape(value[0], depth + 1), f"{len(value)} items"] if value else []
        if isinstance(value, bool):
            return "bool"
        if isinstance(value, (int, float)):
            return "number"
        if value is None:
            return "null"
        if re.fullmatch(r"\d{4}-\d\d-\d\dT[\d:.]+(Z|[+-]\d\d:?\d\d)?", value):
            return "string (date-time)"
        if re.fullmatch(r"\d+", value):
            return "string (digits)"
        return "string"


def parsed(text: str) -> object:
    try:
        return json.loads(text)
    except (ValueError, RecursionError):
        return None


def error_of(clean: Clean, text: str) -> dict:
    body = parsed(text)
    error = body.get("error") if isinstance(body, dict) else None
    out: dict = {"body": clean.shape(body) if body is not None else "not JSON"}
    if isinstance(error, dict):
        out["error.type"] = clean.word(error.get("type"))
        out["error.code"] = clean.word(error.get("code"))
    return out


class Stream:
    """A chat stream, gathered as the adapter gathers it."""

    def __init__(self, clean: Clean, text: str):
        self.text, self.reasoning, self.calls = "", "", {}
        self.done, self.unread = False, 0
        self.delta_fields: set = set()
        self.call_fields: set = set()
        self.finish: list = []
        self.usage = None
        self.usage_in = None
        self.errors: list = []
        self.indexed = True
        for line in text.splitlines():
            if not line.startswith("data:"):
                continue
            data = line[5:].strip()
            if data == "[DONE]":
                self.done = True
                continue
            chunk = parsed(data)
            if not isinstance(chunk, dict):
                self.unread += 1
                continue
            self.take(clean, chunk)

    def take(self, clean: Clean, chunk: dict) -> None:
        if chunk.get("error") is not None:
            self.errors.append(error_of(clean, json.dumps(chunk)))
        choices = chunk.get("choices")
        choice = choices[0] if isinstance(choices, list) and choices and isinstance(choices[0], dict) else {}
        usage, where = chunk.get("usage"), "a chunk of its own"
        if not isinstance(usage, dict):
            usage, where = choice.get("usage"), "inside the choice"
        elif choice:
            where = "the chunk of a choice"
        if isinstance(usage, dict):
            self.usage, self.usage_in = clean.shape(usage), where
        if choice.get("finish_reason") is not None:
            self.finish.append(clean.word(choice["finish_reason"]))
        delta = choice.get("delta")
        if not isinstance(delta, dict):
            return
        self.delta_fields.update(clean.kept(name, FIELD, "<other field>") for name in delta)
        for name, into in (("content", "text"), ("reasoning_content", "reasoning")):
            if isinstance(delta.get(name), str):
                setattr(self, into, getattr(self, into) + delta[name])
        for part in delta.get("tool_calls") or []:
            if not isinstance(part, dict):
                continue
            self.call_fields.update(clean.shape(part))
            self.indexed = self.indexed and "index" in part
            at = part.get("index")
            at = at if isinstance(at, int) else max(len(self.calls) - 1, 0)
            call = self.calls.setdefault(at, {"id": "", "name": "", "arguments": "", "pieces": 0})
            function = part.get("function") or {}
            call["id"] = call["id"] or str(part.get("id") or "")
            call["name"] = call["name"] or str(function.get("name") or "")
            call["arguments"] += str(function.get("arguments") or "")
            call["pieces"] += 1

    def report(self) -> dict:
        calls = [self.calls[at] for at in sorted(self.calls)]
        ids = [call["id"] for call in calls]
        return {
            "delta fields": sorted(self.delta_fields),
            "finish_reason": self.finish,
            "done marker": self.done,
            "chunks not read": self.unread,
            "has text": bool(self.text),
            "has reasoning_content": bool(self.reasoning),
            "usage": self.usage,
            "usage is in": self.usage_in,
            "errors in the stream": self.errors,
            "calls": len(calls),
            "call piece fields": sorted(self.call_fields),
            "every piece has an index": self.indexed if calls else None,
            "ids present and distinct": (all(ids) and len(set(ids)) == len(ids)) if calls else None,
            "every call is named read": all(call["name"] == "read" for call in calls) if calls else None,
            "arguments are whole JSON": all(isinstance(parsed(call["arguments"]), dict) for call in calls) if calls else None,
            "pieces of each call": [call["pieces"] for call in calls],
        }

    def message(self, reasoning: bool) -> dict:
        """The assistant message as the adapter sends it back."""
        message: dict = {"role": "assistant", "content": self.text}
        if reasoning and self.reasoning:
            message["reasoning_content"] = self.reasoning
        message["tool_calls"] = [
            {"id": call["id"], "type": "function",
             "function": {"name": call["name"], "arguments": call["arguments"]}}
            for _, call in sorted(self.calls.items())]
        return message


def qualify(asker: Asker, clean: Clean, model: str, row: dict) -> list:
    """Every step's finding, in the order of STEPS."""
    found: list = []

    def said(name: str, status: int | None, why: str, more: dict) -> None:
        found.append({"step": name, "status": status if status is not None else f"no answer ({why})", **more})

    def chat(name: str, messages: list, tools: bool, **more) -> Stream | None:
        body = {"model": model, "messages": messages, "stream": True, **row["extra"], **more}
        if tools:
            body["tools"] = [TOOL]
        status, text, why = asker.send("/chat/completions", body)
        if status != 200:
            said(name, status, why, error_of(clean, text))
            return None
        stream = Stream(clean, text)
        said(name, status, why, stream.report())
        return stream

    def user(words: str) -> list:
        return [{"role": "user", "content": words}]

    status, text, why = asker.send("/models")
    body = parsed(text)
    listed = body.get("data") if isinstance(body, dict) else None
    more = error_of(clean, text) if status != 200 else {"body": clean.shape(body)}
    if isinstance(listed, list):
        numbers = ("context_length", "context_window", "max_tokens", "max_output_tokens")
        more["models"] = [
            {"id": clean.kept(one.get("id"), MODEL, "<other id>"),
             **{name: one[name] for name in numbers if type(one.get(name)) is int and one[name] < 10**8}}
            for one in listed[:40] if isinstance(one, dict)]
    said("models", status, why, more)

    chat("answer", user("Reply with the single word: ok"), tools=False)

    ask = user("Call the read tool once, with path a.txt. Say nothing else.")
    called = chat("call", ask, tools=True)
    for name, reasoning in (("result", True), ("result-bare", False)):
        if called is None or not called.calls:
            found.append({"step": name, "status": "not sent: no tool call came"})
            continue
        answers = [{"role": "tool", "tool_call_id": call["id"], "content": "one line: ok"}
                   for _, call in sorted(called.calls.items())]
        chat(name, ask + [called.message(reasoning)] + answers, tools=True)

    chat("two-calls", user("Call the read tool twice in this one answer, at once: path a.txt and path b.txt."), tools=True)
    for name, effort in (("effort", row["effort_taken"]), ("effort-other", row["effort_refused"])):
        chat(name, user("Reply with the single word: ok"), tools=False, reasoning_effort=effort)

    status, text, why = asker.send(row["usages"])
    body = parsed(text)
    said("usages", status, why, error_of(clean, text) if status != 200 else {"body": clean.shape(body)})

    status, text, why = asker.send("/models", key="sk-writfold-qualify-not-a-key")
    said("wrong-key", status, why, error_of(clean, text))
    return found


def version() -> str:
    manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    return re.search(r'(?m)^version\s*=\s*"([0-9A-Za-z.\-]+)"', manifest).group(1)


def allowed(base: str, official: str) -> bool:
    """The provider's own address, or a server on this machine."""
    url = urllib.parse.urlsplit(base)
    local = url.scheme == "http" and url.hostname in ("127.0.0.1", "localhost", "::1") and url.username is None
    return base == official or local


def read_key(path: str) -> str:
    try:
        key = Path(path).read_text(encoding="utf-8").strip()
    except (OSError, UnicodeError) as error:
        raise Stop(f"the key file cannot be read ({type(error).__name__})") from None
    if len(key) < 8 or not all("!" <= letter <= "~" for letter in key):
        raise Stop("the key file does not hold one key")
    return key


def run(argv: list) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n", 1)[0])
    parser.add_argument("--provider", choices=sorted(PROVIDERS), default="kimi")
    parser.add_argument("--plan", action="store_true", help="say what would be sent, and send nothing")
    parser.add_argument("--key-file", help="a file that holds the key and nothing else")
    parser.add_argument("--model", help="the model asked, where not the provider's usual one")
    parser.add_argument("--base", help="a server on this machine, for the tests")
    parser.add_argument("--out", help="where the report is written; else it is printed")
    parser.add_argument("--i-have-read-the-plan-rule", action="store_true",
                        help="required where the provider limits which tools may use the key")
    args = parser.parse_args(argv)

    row = PROVIDERS[args.provider]
    base = (args.base or row["base"]).rstrip("/")
    model = args.model or row["model"]
    if not allowed(base, row["base"]):
        raise Stop("--base is for a server on this machine: the key goes to the provider or to no one")
    if not MODEL.fullmatch(model):
        raise Stop("--model is not a model's id")
    print(f"{len(STEPS)} requests to {base}, model {model}, each once:")
    for at, (name, question) in enumerate(STEPS, 1):
        print(f"  {at:2}. {name}: {question}")
    if "notice" in row:
        print(row["notice"])
    if args.plan:
        return 0
    if "notice" in row and not args.i_have_read_the_plan_rule:
        raise Stop("--i-have-read-the-plan-rule is needed to use this key")
    if not args.key_file:
        raise Stop("--key-file is needed")
    key = read_key(args.key_file)
    clean = Clean(key)
    agent = f"writfold/{version()}"
    asker = Asker(base, key, agent, len(STEPS))
    found = qualify(asker, clean, model, row)
    report = json.dumps({"provider": args.provider, "base": base, "model": model, "user-agent": agent,
                         "requests made": asker.made, "findings": found}, indent=2)
    # The last line of defence, whatever the parts above did.
    if key in report:
        raise Stop("the report would hold the key: nothing was written")
    if args.out:
        Path(args.out).write_text(report + "\n", encoding="utf-8")
        print(f"{asker.made} requests made; report written to {args.out}")
    else:
        print(report)
    return 0


def main(argv: list | None = None) -> int:
    try:
        return run(sys.argv[1:] if argv is None else argv)
    except Stop as why:
        print(f"qualify: {why}", file=sys.stderr)
    except KeyboardInterrupt:
        print("qualify: interrupted", file=sys.stderr)
    except Exception as error:  # noqa: BLE001 - no traceback: its values may hold the key
        print(f"qualify: failed ({type(error).__name__}); nothing was written", file=sys.stderr)
    return 1


if __name__ == "__main__":
    sys.exit(main())

"""A case as the files of a KB in a Git repository."""

import json
import os
import subprocess
from pathlib import Path


def toml_list(items: list[str]) -> str:
    return "[" + ", ".join(json.dumps(i) for i in items) + "]"


def kind_vocab(k: dict) -> str:
    parent = f" is {k['parent']}" if k["parent"] else ""
    body: list[str] = []
    if k["lifecycle"]:
        body.append(f"  lifecycle {k['lifecycle']}")
    typed = {f["key"]: f for f in k["fields"]}
    req = set(k["required"])
    for key in k["required"]:
        if key not in typed:
            body.append(f"  {key}: any")
    for f in k["fields"]:
        opt = "" if f["key"] in req else "?"
        if f["shape"] == "text":
            ty = "text"
        elif f["shape"] == "bool":
            ty = "bool"
        elif f["shape"] == "oneOf":
            ty = " | ".join(json.dumps(w) for w in f["words"])
        else:
            lo = "" if f.get("lo") is None else str(f["lo"])
            hi = "" if f.get("hi") is None else str(f["hi"])
            ty = f"int {lo}..{hi}" if (lo or hi) else "int"
        body.append(f"  {f['key']}{opt}: {ty}")
    desc = json.dumps(f"A {k['name']}")
    if not body:
        return f"kind {k['name']}{parent} {desc} {{ }}\n"
    return f"kind {k['name']}{parent} {desc} {{\n" + "\n".join(body) + "\n}\n"


def relation_vocab(x: dict) -> str:
    src = " | ".join(x["src"]) if x["src"] is not None else "any"
    dst = " | ".join(x["dst"]) if x["dst"] is not None else "any"
    desc = json.dumps(f"The {x['name']}")
    body: list[str] = []
    if x["lifecycle"]:
        body.append(f"  lifecycle {x['lifecycle']}")
    if x["each"]:
        word = {"one": "one", "some": "some", "at-most-one": "at most one"}[x["each"]]
        body.append(f"  {word} target per source")
    head = f"relation {x['name']}: {src} -> {dst} {desc}"
    if not body:
        return head + "\n"
    return head + " {\n" + "\n".join(body) + "\n}\n"


def life_vocab(l: dict) -> str:
    body: list[str] = []
    if l["states"]:
        body.append(f"  starts {l['states'][0]}")
    mentioned = {l["states"][0]} if l["states"] else set()
    for a, b in l["edges"]:
        body.append(f"  {a} -> {b}")
        mentioned.add(a)
        mentioned.add(b)
    if l["final"]:
        body.append("  final " + ", ".join(l["final"]))
        mentioned.update(l["final"])
    extra = [s for s in l["states"] if s not in mentioned]
    if extra:
        body.append("  state " + ", ".join(extra))
    return f"lifecycle {l['name']} {{\n" + "\n".join(body) + "\n}\n"


def _encode_part(raw: str, first_part: bool) -> str:
    """Percent-escape one canonical relationship filename part (#1757,
    matching `writfold_core::records::encode_part`)."""
    bs = raw.encode("utf-8")
    n = len(bs)
    out = []
    for i, b in enumerate(bs):
        esc = (
            b < 0x20 or b >= 0x7F or b in b'/\\:*?"<>|%'
            or (b == ord("_") and (
                i == 0 or i + 1 == n
                or (i > 0 and bs[i - 1] == ord("_"))
                or (i + 1 < n and bs[i + 1] == ord("_"))
            ))
            or (b == ord(".") and first_part and i == 0)
        )
        out.append(f"%{b:02X}" if esc else chr(b))
    return "".join(out)


def link_stem(link: dict) -> str:
    """Canonical `<type>__<from>__<to>` stem for a valid link (#1757),
    or its raw `file` stem when unparsed / invalid-word."""
    body = link.get("body")
    if isinstance(body, dict):
        parts = [body.get(k) for k in ("type", "from", "to")]
        if all(isinstance(p, str) and p for p in parts):
            return f"{_encode_part(parts[0], True)}__{_encode_part(parts[1], False)}__{_encode_part(parts[2], False)}"
    return link["file"]


def asset_files(state: dict) -> list[str]:
    names = state.get("asset_files")
    if names and len(names) == len(state["assets"]):
        return names
    return [f"{a['id']}.json" for a in state["assets"]]


def link_files(state: dict) -> list[str]:
    return [f"{link_stem(link)}.json" for link in state["links"]]


def files_of(state: dict) -> dict[str, str]:
    """Every file of a KB state, by path."""
    voc = ".writfold/vocabulary"
    out = {}
    rev_keys = bool(state.get("_reverse_keys"))
    def dump_obj(d: dict) -> str:
        if rev_keys:
            d = dict(reversed(list(d.items())))
        return json.dumps(d, indent=1) + "\n"
    for k in state["vocab"]["kinds"]:
        out[f"{voc}/kind-{k['name']}.vocab"] = kind_vocab(k)
    for x in state["vocab"]["relations"]:
        out[f"{voc}/rel-{x['name']}.vocab"] = relation_vocab(x)
    for l in state["vocab"]["lifecycles"]:
        out[f"{voc}/life-{l['name']}.vocab"] = life_vocab(l)
    for a, name in zip(state["assets"], asset_files(state)):
        out[f"inventory/assets/{name}"] = dump_obj(a)
    for link, name in zip(state["links"], link_files(state)):
        out[f"inventory/relationships/{name}"] = (link.get("raw")
                                                  or dump_obj(link["body"]))
    for e in state.get("extra", []):
        out[e["path"]] = e["text"]
    return out


def write_tree(kb: Path, files: dict[str, str]) -> None:
    """Make the KB's tree exactly `files` (the Git directory aside)."""
    for sub in (".writfold/vocabulary", "inventory/assets", "inventory/relationships"):
        (kb / sub).mkdir(parents=True, exist_ok=True)
        for old in (kb / sub).iterdir():
            if old.is_file() and f"{sub}/{old.name}" not in files:
                old.unlink()
    for path, text in files.items():
        (kb / path).parent.mkdir(parents=True, exist_ok=True)
        (kb / path).write_text(text)


def git(kb: Path, env: dict, *args: str) -> None:
    subprocess.run(["git", "-C", str(kb), *args], check=True, env=env,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def commit(kb: Path, env: dict, files: dict[str, str], message: str) -> None:
    fresh = not (kb / ".git").exists()
    kb.mkdir(parents=True, exist_ok=True)
    write_tree(kb, files)
    if fresh:
        git(kb, env, "init", "-q", "-b", "main")
    git(kb, env, "add", "-A")
    git(kb, env, "commit", "-q", "--allow-empty", "-m", message)


def clone(src: Path, dest: Path, env: dict) -> None:
    subprocess.run(["git", "clone", "-q", str(src), str(dest)], check=True, env=env,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def env_for(bindir: Path, home: Path) -> dict:
    env = {k: v for k, v in os.environ.items() if not k.startswith(("WRITFOLD_", "GIT_"))}
    env.update(PATH=f"{bindir}:{env.get('PATH', '/usr/bin:/bin')}", HOME=str(home),
               GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_NOSYSTEM="1",
               GIT_AUTHOR_NAME="replay", GIT_AUTHOR_EMAIL="replay@example.invalid",
               GIT_COMMITTER_NAME="replay", GIT_COMMITTER_EMAIL="replay@example.invalid")
    return env


def ordered(case: dict) -> tuple[dict, dict[str, str]]:
    """The `order` family's second writing of a case: canonical filenames
    (#1757: path is identity), JSON keys reversed, aliases reversed, links
    written in another order (preserving last-winner per canonical path)."""
    o = case["order"]
    state = {"vocab": case["vocab"], "extra": case.get("extra", []),
             "_reverse_keys": True,
             "assets": [dict(a, aliases=list(reversed(a["aliases"])))
                        if isinstance(a.get("aliases"), list) else a for a in case["assets"]]}
    # Deduplicate by canonical path (last wins, matching files_of) before permuting.
    by_stem: dict[str, dict] = {}
    for link in case["links"]:
        by_stem[link_stem(link)] = link
    unique = [link for link in case["links"] if by_stem.get(link_stem(link)) is link]
    perm = [i for i in o["link_perm"] if i < len(unique)]
    for i in range(len(unique)):
        if i not in perm:
            perm.append(i)
    state["links"] = [dict(unique[old]) for old in perm]
    return state, {}

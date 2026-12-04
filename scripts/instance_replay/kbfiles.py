"""A case as the files of a KB in a Git repository."""

import json
import os
import subprocess
from pathlib import Path


def toml_list(items: list[str]) -> str:
    return "[" + ", ".join(json.dumps(i) for i in items) + "]"


def kind_toml(k: dict) -> str:
    lines = ['schema = "writfold-asset-kind/1"', f'kind = "{k["name"]}"',
             f'description = "A {k["name"]}"']
    if k["parent"]:
        lines.append(f'is_a = "{k["parent"]}"')
    if k["lifecycle"]:
        lines.append(f'lifecycle = "{k["lifecycle"]}"')
    if k["required"]:
        lines.append(f"required = {toml_list(k['required'])}")
    for f in k["fields"]:
        lines += ["", f"[field.{f['key']}]"]
        ty = {"text": "string", "oneOf": "string", "int": "integer", "bool": "boolean"}[f["shape"]]
        lines.append(f'type = "{ty}"')
        if f["shape"] == "oneOf":
            lines.append(f"enum = {toml_list(f['words'])}")
        for bound, name in ((f.get("lo"), "minimum"), (f.get("hi"), "maximum")):
            if bound is not None:
                lines.append(f"{name} = {bound}")
    return "\n".join(lines) + "\n"


def relation_toml(x: dict) -> str:
    lines = ['schema = "writfold-relation/1"', f'relation = "{x["name"]}"',
             f'description = "The {x["name"]}"']
    for key, words in (("from", x["src"]), ("to", x["dst"])):
        if words is not None:
            lines.append(f"{key} = {toml_list(words)}")
    if x["each"]:
        lines.append(f'each_from = "{x["each"]}"')
    if x["lifecycle"]:
        lines.append(f'lifecycle = "{x["lifecycle"]}"')
    return "\n".join(lines) + "\n"


def life_toml(l: dict) -> str:
    edges = [f"{a} -> {b}" for a, b in l["edges"]]
    return (f'schema = "writfold-lifecycle/1"\nlifecycle = "{l["name"]}"\n'
            f"states = {toml_list(l['states'])}\nedges = {toml_list(edges)}\n"
            f"final = {toml_list(l['final'])}\n")


def asset_files(state: dict) -> list[str]:
    names = state.get("asset_files")
    if names and len(names) == len(state["assets"]):
        return names
    return [f"{a['id']}.json" for a in state["assets"]]


def link_files(state: dict) -> list[str]:
    return [f"{link['file']}.json" for link in state["links"]]


def files_of(state: dict) -> dict[str, str]:
    """Every file of a KB state, by path."""
    voc = ".writfold/vocabulary"
    out = {}
    for k in state["vocab"]["kinds"]:
        out[f"{voc}/kinds/{k['name']}.toml"] = kind_toml(k)
    for x in state["vocab"]["relations"]:
        out[f"{voc}/relations/{x['name']}.toml"] = relation_toml(x)
    for l in state["vocab"]["lifecycles"]:
        out[f"{voc}/lifecycles/{l['name']}.toml"] = life_toml(l)
    for a, name in zip(state["assets"], asset_files(state)):
        out[f"inventory/assets/{name}"] = json.dumps(a, indent=1) + "\n"
    for link, name in zip(state["links"], link_files(state)):
        out[f"inventory/relationships/{name}"] = (link.get("raw")
                                                  or json.dumps(link["body"], indent=1) + "\n")
    for e in state.get("extra", []):
        out[e["path"]] = e["text"]
    return out


def write_tree(kb: Path, files: dict[str, str]) -> None:
    """Make the KB's tree exactly `files` (the Git directory aside)."""
    for sub in (".writfold/vocabulary/kinds", ".writfold/vocabulary/relations",
                ".writfold/vocabulary/lifecycles", "inventory/assets", "inventory/relationships"):
        (kb / sub).mkdir(parents=True, exist_ok=True)
        for old in (kb / sub).iterdir():
            if f"{sub}/{old.name}" not in files:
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
    """The `order` family's second writing of a case: other file names,
    links in another order, aliases reversed. Returns it and the map from
    its relationship IDs to the first writing's."""
    o = case["order"]
    state = {"vocab": case["vocab"], "extra": case.get("extra", []),
             "assets": [dict(a, aliases=list(reversed(a["aliases"])))
                        if isinstance(a.get("aliases"), list) else a for a in case["assets"]],
             "asset_files": o["asset_files"]}
    links, back = [], {}
    for new, old in enumerate(o["link_perm"]):
        link = dict(case["links"][old], file=f"s{new}")
        links.append(link)
        back[f"rel:s{new}"] = f"rel:{case['links'][old]['file']}"
    state["links"] = links
    return state, back

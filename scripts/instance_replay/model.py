"""The model's reading of a KB's files, as `Calculus.Instance` data, and the
Lean side that judges it (proofs image, `lake env lean --run`).

The reading is the trusted gather of the RFC's amendment, written once here:
an asset or relationship file that does not parse, an asset whose ID another
file already claimed, and a record whose `kind`, `type`, `from` or `to` is
present and not text are `remainder` members of the coverage (rule 1, 2 and
`interpret_invalid_is_remainder`): they are in no list of assets or links,
and the universe is not whole. A vocabulary file that does not read leaves
the vocabulary not whole; a stray file that is no declaration is not read."""

import json
import subprocess
import time
from pathlib import Path

from .gen import BUILTIN
from .kbfiles import asset_files, link_stem

MODEL_PLANTS = ("count-ignores-status", "present-empty-array", "fit-without-count",
                "alias-end", "ambiguous-target-none", "invalid-is-free",
                "whole-ignores-unread")
LEAN_PLANTS = MODEL_PLANTS[:5]


def lean_str(s: str) -> str:
    return json.dumps(s)


def lean_opt(x, show=lean_str) -> str:
    return "none" if x is None else f"some {show(x)}"


def lean_list(xs: list[str]) -> str:
    return "[" + ", ".join(xs) + "]"


def seen(v) -> str:
    """As `places_kind::seen` reads a raw JSON value (Calculus.Seen)."""
    if isinstance(v, bool):
        return ".bool"
    if isinstance(v, str):
        return ".text"
    if v is None:
        return ".null"
    if isinstance(v, int):
        return f".int ({v})"
    return ".other"


def held(v) -> str:
    """How a record holds a value (Calculus.Instance.Held)."""
    if v is None:
        return ".null"
    if isinstance(v, bool):
        return ".bool"
    if isinstance(v, str):
        return ".blank" if not v.strip() else ".text"
    if isinstance(v, (int, float)):
        return ".number"
    if isinstance(v, list):
        return f".list {'true' if any(isinstance(i, str) for i in v) else 'false'}"
    return ".object"


def text_of(map_: dict, key: str):
    """A non-blank string, trimmed, as the index reads `kind` and `lifecycle`."""
    v = map_.get(key)
    return v.strip() if isinstance(v, str) and v.strip() else None


def names_of(assets: list[dict]) -> list[tuple[str, str]]:
    out = []
    for a in assets:
        for n in a.get("aliases", []):
            if isinstance(n, str):
                out.append((n, a["id"]))
        if isinstance(a.get("locator"), str):
            out.append((a["locator"], a["id"]))
    return out


def target(to: str, assets: list[dict], names: list[tuple[str, str]]):
    """The record a link's `to` resolves to in the index: its ID, else another
    name of exactly one record (`PHASE_B_EDGES`), else none."""
    if any(a["id"] == to for a in assets):
        return to
    ids = sorted({i for n, i in names if n == to})
    return ids[0] if len(ids) == 1 else None


def invalid_word(body: dict) -> bool:
    return any(not isinstance(body.get(k), str) for k in ("type", "from", "to"))


def gather(state: dict, plant: str = "none") -> dict:
    """What the model reads of a KB state: assets, links (with record IDs),
    the remainder, and whether the universe is whole."""
    remainder, rem_links, invalid = 0, {}, 0
    assets, claimed = [], set()
    pairs = sorted(zip(asset_files(state), state["assets"]), key=lambda p: p[0])
    for _, a in pairs:
        if a["id"] in claimed:
            remainder += 1
            continue
        claimed.add(a["id"])
        assets.append(a)
        if "kind" in a and not isinstance(a["kind"], str):
            # A remainder member of the coverage that is also a record the
            # model judges (untyped): it keeps the universe partial and is
            # counted once, as its row (v0.6.0-dev.67, #383).
            invalid += 1
    # Match files_of(): one file per canonical relationship stem (last wins).
    disk_links: dict[str, dict] = {}
    for link in state["links"]:
        disk_links[link_stem(link)] = link
    links = []
    for stem, link in sorted(disk_links.items()):
        if "body" not in link:
            remainder += 1
        elif invalid_word(link["body"]):
            remainder += 1
            rem_links[f"rel:{stem}"] = "free" if plant == "invalid-is-free" else "untyped"
        else:
            links.append(dict(link, file=stem))
    remainder += sum(e["reads"] == "asset" for e in state.get("extra", []))
    whole = (remainder == 0 and invalid == 0) or plant == "whole-ignores-unread"
    if plant == "invalid-is-free":
        whole = whole or (remainder == len(rem_links) and invalid == 0)
    vocab_unread = [e["path"] for e in state.get("extra", []) if e["reads"] == "vocab"]
    any_vocab = any(p.endswith(".vocab") for p in vocab_unread)
    kinds_whole = not any_vocab and not any("/kinds/" in p for p in vocab_unread)
    relations_whole = not any_vocab and not any("/relations/" in p for p in vocab_unread)
    lifecycles_whole = not any_vocab and not any("/lifecycles/" in p for p in vocab_unread)
    return {"assets": assets, "links": links, "whole": whole, "remainder": remainder,
            "rem_links": rem_links,
            "kinds_whole": kinds_whole,
            "relations_whole": relations_whole,
            "lifecycles_whole": lifecycles_whole,
            "vocab_whole": kinds_whole and relations_whole and lifecycles_whole}


# --- Lean data --------------------------------------------------------------------

def lean_kind(k: dict) -> str:
    fields = []
    for f in k["fields"]:
        shape = {"text": ".text", "oneOf": ".oneOf", "bool": ".bool"}.get(f["shape"])
        if shape is None:
            bound = lambda b: f"({lean_opt(b, lambda i: f'({i})')})"
            shape = f".int {bound(f.get('lo'))} {bound(f.get('hi'))}"
        fields.append(f"{{ key := {lean_str(f['key'])}, shape := {shape}, "
                      f"words := {lean_list([lean_str(w) for w in f.get('words', [])])} }}")
    return (f"{{ name := {lean_str(k['name'])}, parent := {lean_opt(k['parent'])}, "
            f"lifecycle := {lean_opt(k['lifecycle'])}, "
            f"required := {lean_list([lean_str(x) for x in k['required']])}, "
            f"fields := {lean_list(fields)} }}")


def lean_relation(x: dict) -> str:
    words = lambda ws: lean_list([lean_str(w) for w in ws])
    each = {None: "none", "one": "some .one", "some": "some .some", "at-most-one": "some .atMostOne"}
    return (f"{{ name := {lean_str(x['name'])}, src := {lean_opt(x['src'], words)}, "
            f"dst := {lean_opt(x['dst'], words)}, each := {each[x['each']]}, "
            f"lifecycle := {lean_opt(x['lifecycle'])} }}")


def lean_life(l: dict) -> str:
    edges = lean_list([f"({lean_str(a)}, {lean_str(b)})" for a, b in l["edges"]])
    return (f"{{ name := {lean_str(l['name'])}, states := {lean_list([lean_str(s) for s in l['states']])}, "
            f"edges := {edges}, final := {lean_list([lean_str(s) for s in l['final']])} }}")


def lean_asset(a: dict) -> str:
    readings = []
    for key, v in a.items():
        text = v if isinstance(v, str) else ""
        readings.append(f"{{ key := {lean_str(key)}, seen := {seen(v)}, held := {held(v)}, "
                        f"text := {lean_str(text)} }}")
    return (f"{{ id := {lean_str(a['id'])}, kind := {lean_opt(text_of(a, 'kind'))}, "
            f"state := {lean_opt(text_of(a, 'lifecycle'))}, values := some {lean_list(readings)} }}")


def lean_atom(atom: str) -> str:
    head, _, rest = atom.partition(":")
    if head in ("out", "in"):
        rel, eq, end = rest.partition("=")
        ctor = ".out" if head == "out" else ".inn"
        return f"{ctor} {lean_str(rel)} ({lean_opt(end if eq else None)})"
    if head == "has":
        return f".has {lean_str(rest)}"
    if head == "fit":
        return f".fitIs .{rest}"
    return f".isK {lean_str(rest)}"


def lean_case(n: int, state: dict, atoms: list[str], proposal, plant: str) -> str:
    g = gather(state, plant)
    v = state["vocab"]
    vocab = (f"{{ kinds := {lean_list([lean_kind(k) for k in v['kinds']])}, "
             f"relations := {lean_list([lean_relation(x) for x in v['relations']])}, "
             f"lifecycles := {lean_list([lean_life(l) for l in v['lifecycles']])}, "
             f"kindsWhole := {'true' if g['kinds_whole'] else 'false'}, "
             f"relationsWhole := {'true' if g['relations_whole'] else 'false'}, "
             f"lifecyclesWhole := {'true' if g['lifecycles_whole'] else 'false'} }}")
    assets, names = g["assets"], names_of(g["assets"])
    links, ids = [], []
    for link in g["links"]:
        b = link["body"]
        links.append(f"{{ rel := {lean_str(b['type'])}, src := {lean_str(b['from'])}, "
                     f"dst := {lean_str(b['to'])}, state := some {lean_str(b.get('status', 'explicit'))}, "
                     f"target := {lean_opt(target(b['to'], assets, names))} }}")
        ids.append(lean_str(f"rel:{link['file']}"))
    whole = "true" if g["whole"] else "false"
    kb = (f"{{ assets := {lean_list([lean_asset(a) for a in assets])}, links := {lean_list(links)}, "
          f"whole := {whole}, builtin := {lean_list([lean_str(t) for t in BUILTIN])}, "
          f"names := {lean_list([f'({lean_str(n)}, {lean_str(i)})' for n, i in names])} }}")
    prop = "none" if not proposal else f"some ({', '.join(lean_str(p) for p in proposal)})"
    return (f"def c{n} : Case := {{ n := {n}, v := {vocab}, kb := {kb}, ids := {lean_list(ids)}, "
            f"atoms := {lean_list([lean_atom(a) for a in atoms])}, scanWhole := {whole}, "
            f"proposal := {prop} }}\n")


def lean_file(prelude: str, cases: list[str], numbers: list[int]) -> str:
    every = ", ".join(f"c{n}" for n in numbers)
    return "\n".join([prelude, "", *cases,
                      f"def main (args : List String) : IO Unit := do\n"
                      f"  let plant := args.headD \"none\"\n"
                      f"  for c in [{every}] do c.report plant\n"])


# --- the Lean side --------------------------------------------------------------------

class Lean:
    """One proofs-image container for a whole run: `Calculus.Where` is built
    once against the checkout's `proofs/Calculus`, and each batch of cases is
    run in it."""

    def __init__(self, image: str, root: Path, work: Path, jobs: int):
        self.work, self.jobs = work, jobs
        self.prelude = (root / "fixtures" / "instance-replay" / "Prelude.lean").read_text()
        work.mkdir(parents=True, exist_ok=True)
        proofs = root / "proofs"
        calculus = proofs / "Calculus"
        self.name = f"instance-replay-{int(time.time() * 1000) % 10**9}"
        mounts = ["-v", f"{calculus}:/work/proofs/Calculus:ro",
                  "-v", f"{proofs / 'Calculus.lean'}:/work/proofs/Calculus.lean:ro",
                  "-v", f"{proofs / 'lakefile.toml'}:/work/proofs/lakefile.toml:ro",
                  "-v", f"{proofs / 'lake-manifest.json'}:/work/proofs/lake-manifest.json:ro",
                  "-v", f"{work}:/replay"]
        subprocess.run(["docker", "run", "-d", "--rm", "--name", self.name, "--network", "none",
                        "--cpus", str(jobs), *mounts, image, "sleep", "infinity"],
                       check=True, capture_output=True, text=True)
        self.batches = 0
        built = self.sh("cd /work/proofs && lake build Calculus.Where >/replay/lake.log 2>&1 "
                        "|| { tail -20 /replay/lake.log >&2; exit 3; }")
        if built.returncode != 0:
            self.close()
            raise SystemExit(f"the Lean side failed to build:\n{built.stderr}")
        self.toolchain = self.sh("cd /work/proofs && lean --version").stdout.strip()

    def sh(self, script: str) -> subprocess.CompletedProcess:
        return subprocess.run(["docker", "exec", self.name, "sh", "-c", script],
                              capture_output=True, text=True)

    def close(self) -> None:
        subprocess.run(["docker", "rm", "-f", self.name], capture_output=True)

    def judge(self, entries: list[tuple[dict, list[str], object]], plant: str) -> list[dict]:
        """Each entry is (state, atoms, proposal); returns, per entry, the
        model's lines: fits by record ID, atoms, expectations, the proposal."""
        self.batches += 1
        tag = f"b{self.batches}"
        chunk = max(1, -(-len(entries) // self.jobs))
        files = []
        for start in range(0, len(entries), chunk):
            numbers = list(range(start, min(start + chunk, len(entries))))
            body = [lean_case(n, *entries[n], plant=plant) for n in numbers]
            path = self.work / f"{tag}_{start}.lean"
            path.write_text(lean_file(self.prelude, body, numbers))
            files.append(path)
        lean_plant = plant if plant in LEAN_PLANTS else "none"
        names = " ".join(f.name for f in files)
        self.sh(f"cd /work/proofs && printf '%s\\n' {names} | xargs -P {self.jobs} -I@ sh -c "
                f"'lake env lean --run /replay/@ {lean_plant} > /replay/@.out 2> /replay/@.err'")
        out = [{"fits": {}, "atoms": {}, "expect": {}, "link": None, "selfcheck": []}
               for _ in entries]
        for f in files:
            err = (self.work / f"{f.name}.err").read_text().strip()
            text = (self.work / f"{f.name}.out").read_text()
            if err:
                raise SystemExit(f"{f.name}: {err[:2000]}")
            for line in text.splitlines():
                parse_line(line, out, f.name, text)
            for suffix in ("", ".out", ".err"):
                (self.work / f"{f.name}{suffix}").unlink(missing_ok=True)
        return out


def parse_line(line: str, out: list[dict], name: str, text: str) -> None:
    parts = line.split(" ")
    if not parts[0].isdigit() or int(parts[0]) >= len(out):
        raise SystemExit(f"{name}: the Lean side did not run:\n{text[:3000]}")
    row = out[int(parts[0])]
    if len(parts) == 4 and parts[1][:1] == "Q" and parts[1][1:].isdigit():
        row["atoms"].setdefault(int(parts[1][1:]), {})[parts[2]] = parts[3]
    elif len(parts) == 3 and parts[1][:1] == "E" and parts[1][1:].isdigit():
        row["expect"][int(parts[1][1:])] = parts[2]
    elif len(parts) == 3 and parts[1] == "L":
        row["link"] = parts[2]
    elif len(parts) == 3 and parts[2] == "SELFCHECK":
        row["selfcheck"].append(parts[1])
    elif len(parts) == 3:
        row["fits"][parts[1]] = parts[2]
    else:
        raise SystemExit(f"{name}: unexpected line {line!r}")

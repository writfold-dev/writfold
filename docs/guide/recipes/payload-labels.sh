#!/bin/sh
# A candidate gate that checks only the labels of a payload (#251): the
# `label`, `title` and `text` values of a JSON payload, or every <text>
# and <title> of an SVG, against a deny list kept beside the gate. A word
# in a key, an `id` attribute or a path is not a label and is not checked.
#
#   payload-labels.sh CANDIDATE DENY_LIST
#
#   exit 0  no label holds a denied word
#   exit 1  a label does; each is named on stdout
#   exit 2  the payload could not be read as JSON or SVG (list 2 in unknown_exit)
#
# The gate's digest covers this script, so editing it makes earlier
# receipts stale. Needs python3.
command -v python3 >/dev/null 2>&1 || exit 2
exec python3 -I - "$1" "$2" <<'PY'
import json, sys, xml.etree.ElementTree as ET
payload, deny = sys.argv[1], sys.argv[2]
words = [w.strip().lower() for w in open(deny, encoding="utf-8") if w.strip() and not w.startswith("#")]
text = open(payload, encoding="utf-8").read()
labels = []
def walk(node, where):
    if isinstance(node, dict):
        for key, value in node.items():
            if key in ("label", "title", "text") and isinstance(value, str):
                labels.append((f"{where}.{key}", value))
            walk(value, f"{where}.{key}")
    elif isinstance(node, list):
        for i, value in enumerate(node):
            walk(value, f"{where}[{i}]")
try:
    walk(json.loads(text), "$")
except ValueError:
    try:
        root = ET.fromstring(text)
    except ET.ParseError:
        print("payload is neither JSON nor SVG")
        sys.exit(2)
    for el in root.iter():
        tag = el.tag.rsplit("}", 1)[-1]
        if tag in ("text", "title", "tspan") and el.text:
            labels.append((f"<{tag}>", el.text))
hits = [(where, value, w) for where, value in labels for w in words if w in value.lower()]
for where, value, w in hits:
    print(f"denied label: {w!r} in {where}: {value!r}")
sys.exit(1 if hits else 0)
PY

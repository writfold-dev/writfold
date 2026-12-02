"""Validate one data graph against one shapes graph with the locked pySHACL.

Run only by scripts/vocabulary-interop, with the interpreter of the fixture's
virtual environment and `-I`:

    python -I validate.py PROFILE SHAPES DATA REPORT

PROFILE lists the SHACL terms the profile names, one per line. A shapes graph
that uses another term of the SHACL namespace is not validated: the answer is
{"unsupported": [...]}, never a conformance. Otherwise the raw validation
report is written to REPORT as Turtle and a JSON summary is printed:
{"conforms": bool, "results": [...], "engine": {...}}. Any failure to read
or validate raises, so the process exits non-zero and the caller records an
engine error.
"""

import json
import sys
from importlib.metadata import version

from pyshacl import validate
from rdflib import Graph, URIRef
from rdflib.namespace import SH

PREFIX = str(SH)


def used_terms(graph: Graph) -> set[str]:
    terms = set()
    for triple in graph:
        for term in triple:
            if isinstance(term, URIRef) and str(term).startswith(PREFIX):
                terms.add("sh:" + str(term)[len(PREFIX):])
    return terms


def short(term) -> str | None:
    if term is None:
        return None
    text = str(term)
    if text.startswith(PREFIX):
        return "sh:" + text[len(PREFIX):]
    return text


def main() -> int:
    profile_path, shapes_path, data_path, report_path = sys.argv[1:5]
    with open(profile_path, encoding="utf-8") as handle:
        profile = {line.split("#")[0].strip() for line in handle} - {""}
    shapes = Graph().parse(shapes_path, format="turtle")
    outside = sorted(used_terms(shapes) - profile)
    engine = {"pyshacl": version("pyshacl"), "rdflib": version("rdflib")}
    if outside:
        print(json.dumps({"unsupported": outside, "engine": engine}))
        return 0
    data = Graph().parse(data_path, format="turtle")
    conforms, report, _ = validate(
        data,
        shacl_graph=shapes,
        ont_graph=shapes,
        inference="none",
        advanced=False,
        abort_on_first=False,
        allow_warnings=False,
    )
    report.serialize(destination=report_path, format="turtle")
    query = """
        PREFIX sh: <http://www.w3.org/ns/shacl#>
        SELECT ?focus ?path ?component ?value WHERE {
          ?r a sh:ValidationResult ; sh:focusNode ?focus ;
             sh:sourceConstraintComponent ?component .
          OPTIONAL { ?r sh:resultPath ?path }
          OPTIONAL { ?r sh:value ?value }
        }"""
    results = sorted(
        (
            {
                "focus": short(row.focus),
                "path": short(row.path),
                "component": short(row.component),
                "value": short(row.value),
            }
            for row in report.query(query)
        ),
        key=lambda r: json.dumps(r, sort_keys=True),
    )
    print(json.dumps({"conforms": bool(conforms), "results": results, "engine": engine}))
    return 0


if __name__ == "__main__":
    sys.exit(main())

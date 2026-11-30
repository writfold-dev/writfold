"""Check the illustrative RDF/SHACL examples, not Writfold admission."""
from importlib.metadata import version
import json
from pathlib import Path

from pyshacl import validate
from rdflib import Graph, Literal, Namespace, RDF

HERE = Path(__file__).resolve().parent
WF = Namespace("urn:writfold:example-vocabulary:")
EX = Namespace("urn:writfold:worked:")
PROV = Namespace("http://www.w3.org/ns/prov#")
SH = Namespace("http://www.w3.org/ns/shacl#")

PINS = {"pyshacl": "0.40.2", "rdflib": "7.6.0"}
for package, expected in PINS.items():
    if version(package) != expected:
        raise SystemExit(f"{package}: expected {expected}, found {version(package)}")

shapes = Graph().parse(HERE / "notion-shapes.ttl", format="turtle")


def graph():
    return Graph().parse(HERE / "notions.ttl", format="turtle")


def set_value(g, subject, predicate, value):
    g.remove((subject, predicate, None))
    g.add((subject, predicate, value))


def newer_failure(g):
    for _, predicate, value in list(g.triples((EX.unitReceipt1, None, None))):
        g.add((EX.unitReceipt2, predicate, value))
    set_value(g, EX.unitReceipt2, WF.sequence, Literal(2))
    set_value(g, EX.unitReceipt2, WF.result, WF.Fail)


cases = [
    ("base structural graph", True, lambda g: None, None),
    ("tool missing identity", False,
     lambda g: g.remove((EX.repoReadV1, WF.canonicalId, None)),
     SH.MinCountConstraintComponent),
    ("skill points at gate as a tool", False,
     lambda g: g.add((EX.verifyClaimsV1, WF.requiresTool, EX.unitV1)),
     SH.ClassConstraintComponent),
    ("receipt missing subject", False,
     lambda g: g.remove((EX.unitReceipt1, WF.subjectRevision, None)),
     SH.MinCountConstraintComponent),
    ("receipt sequence is text", False,
     lambda g: set_value(g, EX.unitReceipt1, WF.sequence, Literal("first")),
     SH.DatatypeConstraintComponent),
    ("step missing run", False,
     lambda g: g.remove((EX.implement, WF.inRun, None)),
     SH.MinCountConstraintComponent),
    ("invocation missing closure", False,
     lambda g: g.remove((EX.invocation1, WF.closureRevision, None)),
     SH.MinCountConstraintComponent),
    ("preparation falsely typed as execution", False,
     lambda g: g.add((EX.invocation1, RDF.type, PROV.Activity)),
     SH.NotConstraintComponent),
    ("candidate points at a tool as invocation", False,
     lambda g: set_value(g, EX.candidate1, WF.forInvocation, EX.repoReadV1),
     SH.ClassConstraintComponent),
    ("unknown gate class", False,
     lambda g: set_value(g, EX.unitV1, WF.gateClass, WF.Mystery),
     SH.InConstraintComponent),
    ("other subject remains structurally valid", True,
     lambda g: set_value(g, EX.unitReceipt1, WF.subjectRevision, EX.subjectV2),
     None),
    ("newer failure remains structurally valid", True, newer_failure, None),
    ("missing profile grant remains structurally valid", True,
     lambda g: g.remove((EX.reviewerV1, WF.grantsTool, EX.gitDiffV1)), None),
]

for name, expected, mutate, component in cases:
    data = graph()
    mutate(data)
    conforms, report, _ = validate(
        data, shacl_graph=shapes, inference="none", meta_shacl=True,
        advanced=False, js=False, do_owl_imports=False,
    )
    components = set(report.objects(None, SH.sourceConstraintComponent))
    if conforms != expected or (component and component not in components):
        raise SystemExit(f"Unexpected result for {name}: {conforms}, {components}")
    print(json.dumps({"case": name, "conforms": conforms,
                      "components": sorted(map(str, components))}))

rows = [(str(row.step), str(row.gate)) for row in graph().query(
    (HERE / "requirements.rq").read_text(encoding="utf-8")
)]
expected_rows = [
    (str(EX.implement), str(EX.unitV1)),
    (str(EX.reflect), str(EX.reflectionReviewedV1)),
    (str(EX.research), str(EX.groundingReviewV1)),
]
if rows != expected_rows:
    raise SystemExit(f"Unexpected query rows: {rows}")
print(json.dumps({"query_rows": rows, "versions": PINS}))
print("Only RDF/SHACL/query examples were checked; no Writfold admission or Lean proof ran.")

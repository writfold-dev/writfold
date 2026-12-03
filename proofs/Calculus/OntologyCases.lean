import Calculus.Ontology
/-!
# Cases the Rust sema is held to (#302)

Small vocabularies, each twice: here, as a Lean literal that `check` judges,
and as files under `fixtures/vocabulary-wf/<case>/`, which the Rust sema
reads (`crates/writfold-kb/tests/vocab_wf_cases.rs`). `proofs/wf_cases.py`
holds the two together: the same case names, and the diagnostic codes of
each case's faults (`fixtures/vocabulary-wf/codes.toml`) equal the codes in
its `expected.codes`. Each case is a `theorem` proved by `decide`. This is
tested parity between two judges of the same cases, not a theorem about the
Rust: that `check` agrees with `WF` is `Calculus.Ontology`.
-/
namespace Calculus.Ontology

/-- Case `ok-harbor`: The harbor estate as files: a subkind with typed fields, a relation and a lifecycle. Nothing is wrong. -/
def case_ok_harbor : Vocabulary where
  kinds := [{ name := "workload", required := ["locator"] },
    { name := "service", parent := some "workload", lifecycle := some "svc", required := ["criticality"], fields := [{ key := "latency_budget_ms", shape := .int (some 0) none }, { key := "criticality", shape := .oneOf, words := ["low", "medium", "high"] }] },
    { name := "database" }]
  relations := [{ name := "depends-on", src := some ["service"], dst := some ["workload", "database"] }]
  lifecycles := [{ name := "svc", states := ["draft", "live", "retired"], edges := [("draft", "live"), ("live", "retired")], final := ["retired"] }]

/-- Case `ok-harbor` is judged as its files are. -/
theorem judged_ok_harbor : check case_ok_harbor = [] := by decide

/-- Case `ok-namespaced`: A kind in a namespace under a root kind, and a relation that names the qualified kind. Nothing is wrong. -/
def case_ok_namespaced : Vocabulary where
  kinds := [{ name := "service", lifecycle := some "svc" },
    { name := "infra/db", parent := some "service" }]
  relations := [{ name := "hosts", src := some ["infra/db"], dst := some ["service"] }]
  lifecycles := [{ name := "svc", states := ["draft", "live", "retired"], edges := [("draft", "live"), ("live", "retired")], final := ["retired"] }]

/-- Case `ok-namespaced` is judged as its files are. -/
theorem judged_ok_namespaced : check case_ok_namespaced = [] := by decide

/-- Case `ok-warnings`: What the sema warns of (an unreachable state, a dead end, an edge in both lists, `required` naming no field) is outside well-formedness. -/
def case_ok_warnings : Vocabulary where
  kinds := [{ name := "service", required := ["owner"] }]
  relations := []
  lifecycles := [{ name := "svc", states := ["draft", "live", "orphan", "stuck"], edges := [("draft", "live"), ("orphan", "live")], past := [("draft", "live")] }]

/-- Case `ok-warnings` is judged as its files are. -/
theorem judged_ok_warnings : check case_ok_warnings = [] := by decide

/-- Case `kind-twice`: A kind declared twice. -/
def case_kind_twice : Vocabulary where
  kinds := [{ name := "a" },
    { name := "a" }]
  relations := []
  lifecycles := []

/-- Case `kind-twice` is judged as its files are. -/
theorem judged_kind_twice : check case_kind_twice = [.kindTwice "a", .kindTwice "a"] := by decide

/-- Case `relation-twice`: A relation declared twice. -/
def case_relation_twice : Vocabulary where
  kinds := []
  relations := [{ name := "r" },
    { name := "r" }]
  lifecycles := []

/-- Case `relation-twice` is judged as its files are. -/
theorem judged_relation_twice : check case_relation_twice = [.relationTwice "r", .relationTwice "r"] := by decide

/-- Case `lifecycle-twice`: A lifecycle declared twice. -/
def case_lifecycle_twice : Vocabulary where
  kinds := []
  relations := []
  lifecycles := [{ name := "svc", states := ["draft", "live", "retired"], edges := [("draft", "live"), ("live", "retired")], final := ["retired"] },
    { name := "svc", states := ["draft", "live", "retired"], edges := [("draft", "live"), ("live", "retired")], final := ["retired"] }]

/-- Case `lifecycle-twice` is judged as its files are. -/
theorem judged_lifecycle_twice : check case_lifecycle_twice = [.lifecycleTwice "svc", .lifecycleTwice "svc"] := by decide

/-- Case `short-ambiguous`: The ambiguous short name: two kinds at one step, so a reference to `x` has no one answer. -/
def case_short_ambiguous : Vocabulary where
  kinds := [{ name := "x" },
    { name := "x" }]
  relations := [{ name := "r", src := some ["x"] }]
  lifecycles := []

/-- Case `short-ambiguous` is judged as its files are. -/
theorem judged_short_ambiguous : check case_short_ambiguous = [.kindTwice "x", .kindTwice "x"] := by decide

/-- Case `parent-undeclared`: An `is_a` that names no kind. The kind's chain is broken too, which the sema does not say twice. -/
def case_parent_undeclared : Vocabulary where
  kinds := [{ name := "a" },
    { name := "b", parent := some "ghost" }]
  relations := []
  lifecycles := []

/-- Case `parent-undeclared` is judged as its files are. -/
theorem judged_parent_undeclared : check case_parent_undeclared = [.chainBroken "b", .parentUndeclared "b" "ghost"] := by decide

/-- Case `chain-loop`: Two kinds that are each other's parent. -/
def case_chain_loop : Vocabulary where
  kinds := [{ name := "a", parent := some "b" },
    { name := "b", parent := some "a" }]
  relations := []
  lifecycles := []

/-- Case `chain-loop` is judged as its files are. -/
theorem judged_chain_loop : check case_chain_loop = [.chainBroken "a", .chainBroken "b"] := by decide

/-- Case `kind-life-undeclared`: A kind that names a lifecycle nobody declares. -/
def case_kind_life_undeclared : Vocabulary where
  kinds := [{ name := "a", lifecycle := some "ghost" }]
  relations := []
  lifecycles := []

/-- Case `kind-life-undeclared` is judged as its files are. -/
theorem judged_kind_life_undeclared : check case_kind_life_undeclared = [.kindLifeUndeclared "a" "ghost"] := by decide

/-- Case `relation-life-undeclared`: A relation that names a lifecycle nobody declares. -/
def case_relation_life_undeclared : Vocabulary where
  kinds := [{ name := "a" }]
  relations := [{ name := "r", src := some ["a"], lifecycle := some "ghost" }]
  lifecycles := []

/-- Case `relation-life-undeclared` is judged as its files are. -/
theorem judged_relation_life_undeclared : check case_relation_life_undeclared = [.relationLifeUndeclared "r" "ghost"] := by decide

/-- Case `end-empty`: A `from` that lists no kind. -/
def case_end_empty : Vocabulary where
  kinds := [{ name := "a" }]
  relations := [{ name := "r", src := some [], dst := some ["a"] }]
  lifecycles := []

/-- Case `end-empty` is judged as its files are. -/
theorem judged_end_empty : check case_end_empty = [.endEmpty "r"] := by decide

/-- Case `end-undeclared`: An end that names no kind. -/
def case_end_undeclared : Vocabulary where
  kinds := [{ name := "a" }]
  relations := [{ name := "r", src := some ["a", "ghost"] }]
  lifecycles := []

/-- Case `end-undeclared` is judged as its files are. -/
theorem judged_end_undeclared : check case_end_undeclared = [.endUndeclared "r" "ghost"] := by decide

/-- Case `end-twice`: An end that lists a kind twice. -/
def case_end_twice : Vocabulary where
  kinds := [{ name := "a" }]
  relations := [{ name := "r", src := some ["a", "a"] }]
  lifecycles := []

/-- Case `end-twice` is judged as its files are. -/
theorem judged_end_twice : check case_end_twice = [.endTwice "r" "a", .endTwice "r" "a"] := by decide

/-- Case `key-twice`: A kind that declares one field key twice. -/
def case_key_twice : Vocabulary where
  kinds := [{ name := "a", fields := [{ key := "size", shape := .text }, { key := "size", shape := .text }] }]
  relations := []
  lifecycles := []

/-- Case `key-twice` is judged as its files are. -/
theorem judged_key_twice : check case_key_twice = [.keyTwice "a" "size", .keyTwice "a" "size"] := by decide

/-- Case `bounds-inverted`: A field whose `minimum` is above its `maximum`. -/
def case_bounds_inverted : Vocabulary where
  kinds := [{ name := "a", fields := [{ key := "size", shape := .int (some 10) (some 5) }] }]
  relations := []
  lifecycles := []

/-- Case `bounds-inverted` is judged as its files are. -/
theorem judged_bounds_inverted : check case_bounds_inverted = [.boundsInverted "a" "size"] := by decide

/-- Case `enum-empty`: A field with an `enum` that lists nothing. -/
def case_enum_empty : Vocabulary where
  kinds := [{ name := "a", fields := [{ key := "tier", shape := .oneOf, words := [] }] }]
  relations := []
  lifecycles := []

/-- Case `enum-empty` is judged as its files are. -/
theorem judged_enum_empty : check case_enum_empty = [.enumEmpty "a" "tier"] := by decide

/-- Case `enum-twice`: A field with an `enum` that lists a word twice. -/
def case_enum_twice : Vocabulary where
  kinds := [{ name := "a", fields := [{ key := "tier", shape := .oneOf, words := ["low", "low"] }] }]
  relations := []
  lifecycles := []

/-- Case `enum-twice` is judged as its files are. -/
theorem judged_enum_twice : check case_enum_twice = [.enumTwice "a" "tier" "low", .enumTwice "a" "tier" "low"] := by decide

/-- Case `life-conflict`: A subkind that names another lifecycle than its parent. -/
def case_life_conflict : Vocabulary where
  kinds := [{ name := "a", lifecycle := some "one" },
    { name := "b", parent := some "a", lifecycle := some "two" }]
  relations := []
  lifecycles := [{ name := "one", states := ["draft", "live", "retired"], edges := [("draft", "live"), ("live", "retired")], final := ["retired"] },
    { name := "two", states := ["draft", "live", "retired"], edges := [("draft", "live"), ("live", "retired")], final := ["retired"] }]

/-- Case `life-conflict` is judged as its files are. -/
theorem judged_life_conflict : check case_life_conflict = [.lifeConflict "b" "a"] := by decide

/-- Case `life-conflict-far`: A subkind whose parent names its lifecycle, and whose
grandparent names another: it conflicts with the grandparent too (#336). -/
def case_life_conflict_far : Vocabulary where
  kinds := [{ name := "a", lifecycle := some "one" },
    { name := "b", parent := some "a", lifecycle := some "two" },
    { name := "c", parent := some "b", lifecycle := some "two" }]
  relations := []
  lifecycles := [{ name := "one", states := ["draft", "live", "retired"], edges := [("draft", "live"), ("live", "retired")], final := ["retired"] },
    { name := "two", states := ["draft", "live", "retired"], edges := [("draft", "live"), ("live", "retired")], final := ["retired"] }]

/-- Case `life-conflict-far` is judged as its files are. -/
theorem judged_life_conflict_far : check case_life_conflict_far = [.lifeConflict "b" "a", .lifeConflict "c" "a"] := by decide

/-- Case `states-empty`: A lifecycle with no states. -/
def case_states_empty : Vocabulary where
  kinds := []
  relations := []
  lifecycles := [{ name := "svc", states := [], edges := [] }]

/-- Case `states-empty` is judged as its files are. -/
theorem judged_states_empty : check case_states_empty = [.statesEmpty "svc"] := by decide

/-- Case `state-twice`: A lifecycle that lists a state twice. -/
def case_state_twice : Vocabulary where
  kinds := []
  relations := []
  lifecycles := [{ name := "svc", states := ["a", "a"], edges := [] }]

/-- Case `state-twice` is judged as its files are. -/
theorem judged_state_twice : check case_state_twice = [.stateTwice "svc" "a", .stateTwice "svc" "a"] := by decide

/-- Case `edge-undeclared`: An edge into a state the lifecycle does not list. -/
def case_edge_undeclared : Vocabulary where
  kinds := []
  relations := []
  lifecycles := [{ name := "svc", states := ["a", "b"], edges := [("a", "c")] }]

/-- Case `edge-undeclared` is judged as its files are. -/
theorem judged_edge_undeclared : check case_edge_undeclared = [.edgeUndeclared "svc" "a" "c"] := by decide

/-- Case `edge-self`: An edge from a state to itself. -/
def case_edge_self : Vocabulary where
  kinds := []
  relations := []
  lifecycles := [{ name := "svc", states := ["a", "b"], edges := [("a", "b"), ("a", "a")] }]

/-- Case `edge-self` is judged as its files are. -/
theorem judged_edge_self : check case_edge_self = [.edgeSelf "svc" "a", .edgeSelf "svc" "a"] := by decide

/-- Case `edge-from-final`: An edge out of a final state. -/
def case_edge_from_final : Vocabulary where
  kinds := []
  relations := []
  lifecycles := [{ name := "svc", states := ["a", "b"], edges := [("a", "b"), ("b", "a")], final := ["b"] }]

/-- Case `edge-from-final` is judged as its files are. -/
theorem judged_edge_from_final : check case_edge_from_final = [.edgeFromFinal "svc" "b" "a"] := by decide

/-- Case `edge-twice`: An edge listed twice in one list. -/
def case_edge_twice : Vocabulary where
  kinds := []
  relations := []
  lifecycles := [{ name := "svc", states := ["a", "b"], edges := [("a", "b"), ("a", "b")] }]

/-- Case `edge-twice` is judged as its files are. -/
theorem judged_edge_twice : check case_edge_twice = [.edgeTwice "svc" "a" "b", .edgeTwice "svc" "a" "b"] := by decide

/-- Case `final-undeclared`: A final state the lifecycle does not list. -/
def case_final_undeclared : Vocabulary where
  kinds := []
  relations := []
  lifecycles := [{ name := "svc", states := ["a", "b"], edges := [("a", "b")], final := ["c"] }]

/-- Case `final-undeclared` is judged as its files are. -/
theorem judged_final_undeclared : check case_final_undeclared = [.finalUndeclared "svc" "c"] := by decide

/-- Case `final-twice`: A final state listed twice. -/
def case_final_twice : Vocabulary where
  kinds := []
  relations := []
  lifecycles := [{ name := "svc", states := ["a", "b"], edges := [("a", "b")], final := ["b", "b"] }]

/-- Case `final-twice` is judged as its files are. -/
theorem judged_final_twice : check case_final_twice = [.finalTwice "svc" "b", .finalTwice "svc" "b"] := by decide

/-- Case `needs-not-edge`: A `[needs]` entry for a change the lifecycle does not make. -/
def case_needs_not_edge : Vocabulary where
  kinds := []
  relations := []
  lifecycles := [{ name := "svc", states := ["a", "b"], edges := [("a", "b")], needs := [(("b", "a"), ["gate:x"])] }]

/-- Case `needs-not-edge` is judged as its files are. -/
theorem judged_needs_not_edge : check case_needs_not_edge = [.needsNotEdge "svc" "b" "a"] := by decide

end Calculus.Ontology

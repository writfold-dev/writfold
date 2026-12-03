import Calculus.Instance
/-!
The Lean half of `scripts/instance-replay` (#341). The script writes each
generated KB below this prelude as `Calculus.Instance` data, and `main`
prints the fit `Calculus.Instance.fit` gives each asset and `linkFit` each
relationship, one line per record: `<case> <record id> <fit>`. A test
harness, not a proof: it decides nothing, and the proofs gate does not
build it.

`main plant` with a plant name evaluates a model wrong in one known way
instead (`Planted.fitWith`), so a run can show the replay finds what it is
for. `Planted.fitWith "none"` is assembled from the same pieces, and every
line checks it against `fit`: a plant differs from the model only by its
plant.
-/
open Calculus Calculus.Ontology Calculus.Instance

def fitWord : Fit → String
  | .free => "free"
  | .fits => "fits"
  | .misfit => "misfit"
  | .untyped => "untyped"

namespace Planted

/-- A count that ignores status: every link counts, closed or not. -/
def endsIgnoringStatus (_ : Vocabulary) (kb : KB) (a : Asset) (r : RelationDecl) :
    List String × Bool :=
  let ls := kb.links.filter (fun l => kb.fromIs l.src a.id = .yes ∧ l.rel = r.name)
  (ls.filterMap (·.target), kb.whole && ls.all (fun l => l.target.isSome))

/-- A count that reads a link's `from` as written (#343). -/
def endsAsWritten (v : Vocabulary) (kb : KB) (a : Asset) (r : RelationDecl) :
    List String × Bool :=
  let t := Table.of v r.lifecycle
  let ls := kb.links.filter (fun l => l.src = a.id ∧ l.rel = r.name)
  let yes := ls.filter (fun l => l.live t = .yes)
  (yes.filterMap (·.target),
    kb.whole && ls.all (fun l => l.live t ≠ .unknown) && yes.all (fun l => l.target.isSome))

/-- A presence that takes an empty array. -/
def presentEmpty : Held → Bool → Bool
  | .list _, _ => true
  | h, t => h.present t

/-- `countPlaces` over a given reading of the ends. -/
def countWith (ends : Vocabulary → KB → Asset → RelationDecl → List String × Bool)
    (v : Vocabulary) (kb : KB) (a : Asset) : List Fit :=
  v.relations.filterMap (fun r => match r.each with
    | none => none
    | some ask =>
      if v.takes r a.kind then some (placed .yes (counted ask (ends v kb a r).2 (ends v kb a r).1))
      else none)

/-- `requiredPlaces` over a given presence. -/
def requiredWith (present : Held → Bool → Bool) (a : Asset) (ds : List KindDecl) : List Fit :=
  let keys := ds.flatMap (fun e => e.fields.map (·.key))
  ds.flatMap (fun d => d.required.map (fun key =>
    placed .yes (search true (present (a.held key) (decide (key ∈ keys))))))

/-- `kindPlaces` over a given presence. -/
def kindWith (present : Held → Bool → Bool) (v : Vocabulary) (a : Asset) (w : Name) : List Fit :=
  match v.kindDecl w with
  | none => []
  | some _ =>
    let ds := v.chainDecls w
    requiredWith present a ds ++ fieldPlaces a ds ++ chainPlace v w

/-- An asset's fit under a plant; `"none"` is `Instance.fit`. -/
def fitWith (plant : String) (v : Vocabulary) (kb : KB) (a : Asset) : Fit :=
  let present := if plant = "present-empty-array" then presentEmpty else Held.present
  let ends := if plant = "count-ignores-status" then endsIgnoringStatus
    else if plant = "alias-end" then endsAsWritten else endsOf
  let counts := if plant = "fit-without-count" then [] else countWith ends v kb a
  Fit.all ([kindPlace v a] ++ (match a.kind with | none => [] | some w => kindWith present v a w) ++
    statePlace a.state (assetTable v a) ++ counts)

end Planted

/-- One generated KB: its case number, vocabulary, records, and the record
ID of each link, in order. -/
structure Case where
  n : Nat
  v : Vocabulary
  kb : KB
  ids : List String

def Case.report (plant : String) (c : Case) : IO Unit := do
  for a in c.kb.assets do
    let f := fit c.v c.kb a
    if Planted.fitWith "none" c.v c.kb a ≠ f then
      IO.println s!"{c.n} {a.id} SELFCHECK"
    IO.println s!"{c.n} {a.id} {fitWord (Planted.fitWith plant c.v c.kb a)}"
  for (l, id) in c.kb.links.zip c.ids do
    IO.println s!"{c.n} {id} {fitWord (linkFit c.v c.kb l)}"

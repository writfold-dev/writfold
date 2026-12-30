import Calculus.Where
/-!
The Lean half of `scripts/instance-replay` (#341, #345). The script writes
each generated KB below this prelude as `Calculus.Instance` data, and `main`
prints the fit `Calculus.Instance.fit` gives each asset and `linkFit` each
relationship, one line per record: `<case> <record id> <fit>`. A test
harness, not a proof: it decides nothing, and the proofs gate does not
build it.

Since v0.6.0-dev.66 (#345) a case also carries query atoms, whether the
scan's universe (every asset file) read whole, and a proposed
`record link`. Each atom is judged of every asset by `outAtom`, `inAtom`,
`hasAtom`, `fitAtom` or `isA` (`<case> Q<i> <id> yes|no|unknown`), the scan
by `Calculus.expect .none` (`<case> E<i> holds|violated|unknown`), and the
proposal by its fit and its excess (`<case> L refused|admitted`). What the
calculus has no definition for is read here, as test code that decides
nothing in the product: `is:` (`isAtom`, the rule `matching/eval.rs` states over `isA`), and a proposed
link's refusal (`refuses`). A query's written target is the calculus's
`overTarget` since v0.6.0-dev.67 (#380).

`main plant` with a plant name evaluates a model wrong in one known way
instead (`Planted.fitWith`, `Planted.overTarget`), so a run can show the
replay finds what it is for. `Planted.fitWith "none"` is assembled from the
same pieces, and every line checks it against `fit`: a plant differs from
the model only by its plant.
-/
open Calculus Calculus.Ontology Calculus.Instance

def fitWord : Fit → String
  | .free => "free"
  | .fits => "fits"
  | .misfit => "misfit"
  | .untyped => "untyped"

def triWord : Tri → String
  | .yes => "yes"
  | .no => "no"
  | .unknown => "unknown"

def expectWord : Tri → String
  | .yes => "holds"
  | .no => "violated"
  | .unknown => "unknown"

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
  (if v.relationsWhole then [] else [placed .yes .unknown]) ++
  v.relations.filterMap (fun r => match r.each with
    | none => none
    | some ask =>
      match v.takes r a.kind with
      | .yes => some (countFit .yes (counted ask (ends v kb a r).2 (ends v kb a r).1))
      | .unknown => some (countFit .unknown .unknown)
      | .no => none)

/-- `requiredPlaces` over a given presence. -/
def requiredWith (present : Held → Bool → Bool) (v : Vocabulary) (a : Asset) (w : Name)
    (ds : List KindDecl) : List Fit :=
  let keys := ds.flatMap (fun e => e.fields.map (·.key))
  let whole := (climb v.up v.kinds.length w).2
  ds.flatMap (fun d => d.required.map (fun key =>
    let typed := decide (key ∈ keys)
    let h := a.held key
    let read := present h typed
    let fact := if typed || whole || read = present h true then search true read else .unknown
    placed .yes fact))

/-- `kindPlaces` over a given presence. -/
def kindWith (present : Held → Bool → Bool) (v : Vocabulary) (a : Asset) (w : Name) : List Fit :=
  match v.kindDecl w with
  | none => []
  | some _ =>
    let ds := v.chainDecls w
    requiredWith present v a w ds ++ fieldPlaces a ds ++ chainPlace v w

/-- An asset's fit under a plant; `"none"` is `Instance.fit`. -/
def fitWith (plant : String) (v : Vocabulary) (kb : KB) (a : Asset) : Fit :=
  let present := if plant = "present-empty-array" then presentEmpty else Held.present
  let ends := if plant = "count-ignores-status" then endsIgnoringStatus
    else if plant = "alias-end" then endsAsWritten else endsOf
  let counts := if plant = "fit-without-count" then [] else countWith ends v kb a
  Fit.all ([kindPlace v a] ++ (match a.kind with | none => [] | some w => kindWith present v a w) ++
    statePlace a.state (assetTable v a) ++ counts)

/-- A query atom as `find --where` takes it. -/
inductive Atom where
  | out (rel : String) (to : Option String)
  | inn (rel : String) (src : Option String)
  | has (key : String)
  | fitIs (w : Fit)
  | isK (k : String)

/-- An atom over a written target: `Calculus.Instance.overTarget` (law R,
#380, in the calculus since v0.6.0-dev.67). The plant
`ambiguous-target-none` matches an ambiguous target as written instead. -/
def overTarget (plant : String) (kb : KB) (f : Option String → Tri) : Option String → Tri
  | none => f none
  | some t =>
    if plant = "ambiguous-target-none" ∧ kb.endOf t = .ambiguous then f (some t)
    else Calculus.Instance.overTarget kb f (some t)

/-- `is:K`, as `matching/eval.rs` states it over `isA`: a record with no
kind word is not `K`; a kind no file declares is not `K` once every kind
file read, and a doubt otherwise; a declared kind climbs its chain. -/
def isAtom (v : Vocabulary) (a : Asset) (k : String) : Tri :=
  match a.kind with
  | none => .no
  | some w =>
    if w ∈ v.kindNames then isA v.up v.kinds.length (fun x => decide (x = k)) w
    else search v.kindsWhole false

def Atom.judge (plant : String) (v : Vocabulary) (kb : KB) (a : Asset) : Atom → Tri
  | .out rel to => overTarget plant kb (fun t => outAtom v kb a rel t) to
  | .inn rel src => overTarget plant kb (fun s => inAtom v kb a rel s) src
  | .has key => hasAtom v a key
  | .fitIs w => fitAtom v kb a w
  | .isK k => isAtom v a k

end Planted

/-- A write the vocabulary admits: its fit is free or fits. -/
def admitted : Fit → Bool
  | .free | .fits => true
  | _ => false

/-- Whether `record link rel src dst` (status `explicit`) is refused: the
new link's fit is not admitted, or it is from one asset that a relation
asking at most one end already has a different live end for. -/
def refuses (v : Vocabulary) (kb : KB) (rel src dst : String) : Bool :=
  let res : Option String := match kb.endOf dst with
    | .one x => some x
    | _ => none
  let l : Link := { rel := rel, src := src, dst := dst, state := some "explicit", target := res }
  let excess := match v.relationDecl rel, kb.endOf src with
    | some r, .one x =>
      match r.each, kb.assets.find? (fun a => a.id = x) with
      | some .some, _ => false
      | none, _ => false
      | some _, some a =>
        let es := (endsOf v kb a r).1
        let t := res.getD dst
        v.takes r a.kind = .yes && l.live (Table.of v r.lifecycle) = .yes && !(es.contains t) &&
          differ (es ++ [t])
      | some _, none => false
    | _, _ => false
  let existsTriple := kb.links.any (fun x => x.rel == rel && x.src == src && x.dst == dst)
  existsTriple || !(admitted (linkFit v kb l)) || excess

/-- One generated KB: its case number, vocabulary, records, and the record
ID of each link, in order; the query atoms put to it, whether the scan's
universe (every asset file) read whole, and a proposed `record link`. -/
structure Case where
  n : Nat
  v : Vocabulary
  kb : KB
  ids : List String
  atoms : List Planted.Atom := []
  scanWhole : Bool := true
  proposal : Option (String × String × String) := none

def atomScanWhole (v : Vocabulary) (recordsWhole : Bool) : Planted.Atom → Bool
  | .fitIs _ => recordsWhole && v.whole
  | .isK _ | .has _ => recordsWhole && v.kindsWhole
  | .out _ _ | .inn _ _ => recordsWhole && v.relationsWhole && v.lifecyclesWhole

def Case.report (plant : String) (c : Case) : IO Unit := do
  for a in c.kb.assets do
    let f := fit c.v c.kb a
    if Planted.fitWith "none" c.v c.kb a ≠ f then
      IO.println s!"{c.n} {a.id} SELFCHECK"
    IO.println s!"{c.n} {a.id} {fitWord (Planted.fitWith plant c.v c.kb a)}"
  for (l, id) in c.kb.links.zip c.ids do
    IO.println s!"{c.n} {id} {fitWord (linkFit c.v c.kb l)}"
  for (atom, i) in c.atoms.zipIdx do
    let rs := c.kb.assets.map (fun a => (a, atom.judge plant c.v c.kb a))
    for (a, r) in rs do
      IO.println s!"{c.n} Q{i} {a.id} {triWord r}"
    let scan : Scan := ⟨(rs.filter (·.2 = .yes)).length, (rs.filter (·.2 = .unknown)).length,
      atomScanWhole c.v c.scanWhole atom⟩
    IO.println s!"{c.n} E{i} {expectWord (expect .none scan)}"
  match c.proposal with
  | none => pure ()
  | some (rel, src, dst) =>
    IO.println s!"{c.n} L {if refuses c.v c.kb rel src dst then "refused" else "admitted"}"

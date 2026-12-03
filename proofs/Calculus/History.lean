import Calculus.Account
import Calculus.Where
/-!
# Links from history (#31, RFC 2026-11-20-links-from-trailers-and-at-commit)

"What is the tracker item for Z" is answered from commit trailers: a commit
that touched the file of record `Z` and names a tracker item under a counted
trailer key (`Refs: #31`). Two statements come before the parser:

- **A derived edge is never a live link.** `Instance.live` is said of
  relationship records only. An edge learned from history is held beside
  the records, never among them, so `out:`, `in:`, `each_from` (the count)
  and `fit:` read the same whatever history adds
  (`derived_never_a_record`, and the four readers after it).
- **"No tracker item" needs the whole history (law U).** The walk behind a
  record is a universe: the commits read are judged; history past a
  shallow clone's boundary, past the walk's limit, and each counted trailer
  whose value names nothing readable are left over. "None" is said only
  over a walk with nothing left over (`no_tracker_needs_whole`); a shallow
  clone, a cut walk or an unread trailer says unknown when it found nothing
  (`shallow_never_none`, `cut_never_none`, `unread_never_none`). A tracker
  item found is found in any walk (`tracked_witness`).

Which trailer lines count, the reference forms and the walk itself are
tested IO (`writfold-kb`'s `history` module). The Rust says the second
statement through the proved `account::whole` and `account::search`.
-/
namespace Calculus.History

open Calculus.Ontology
open Calculus.Instance

/-! ## A derived edge is beside the records -/

/-- A link learned from history: commit `commit` touched the file of record
`subject` and names tracker item `ref` under a counted trailer key. No file
states it; it is never a relationship record. -/
structure Derived where
  subject : String
  ref : String
  commit : String
  deriving DecidableEq, Repr

/-- What a read holds: the KB's records, and beside them the edges derived
from history. -/
structure Held where
  kb : KB
  derived : List Derived := []

/-- The link a derived edge would be if a relationship record stated it. -/
def Derived.asLink (d : Derived) : Link :=
  { rel := "tracks", src := d.subject, dst := d.ref, target := some d.ref }

/-- The records a vocabulary reads: the KB's own. -/
def Held.records (h : Held) : KB := h.kb

/-- A read that has learned more edges from history. -/
def Held.learn (h : Held) (ds : List Derived) : Held :=
  { h with derived := h.derived ++ ds }

/-- A derived edge is never a live link: whatever history adds, the
records a vocabulary reads, and so the links `Instance.live` is said of,
are the same. -/
theorem derived_never_a_record (h : Held) (ds : List Derived) :
    (h.learn ds).records = h.records := rfl

/-- The count (`each_from`) finds the same ends whatever history adds. -/
theorem ends_ignore_derived (v : Vocabulary) (h : Held) (ds : List Derived) (a : Asset)
    (r : RelationDecl) : endsOf v (h.learn ds).records a r = endsOf v h.records a r := by
  rw [derived_never_a_record]

/-- `out:` reads the same whatever history adds. -/
theorem out_ignores_derived (v : Vocabulary) (h : Held) (ds : List Derived) (a : Asset)
    (rel : Name) (to : Option String) :
    outAtom v (h.learn ds).records a rel to = outAtom v h.records a rel to := by
  rw [derived_never_a_record]

/-- `in:` reads the same whatever history adds. -/
theorem in_ignores_derived (v : Vocabulary) (h : Held) (ds : List Derived) (a : Asset)
    (rel : Name) (src : Option String) :
    inAtom v (h.learn ds).records a rel src = inAtom v h.records a rel src := by
  rw [derived_never_a_record]

/-- `fit:` reads the same whatever history adds. -/
theorem fit_ignores_derived (v : Vocabulary) (h : Held) (ds : List Derived) (a : Asset)
    (w : Fit) : fitAtom v (h.learn ds).records a w = fitAtom v h.records a w := by
  rw [derived_never_a_record]

/-! ## The walk behind a record (law U) -/

/-- How a walk of the history behind a record went: `shallow`, history
stops at a shallow clone's boundary; `cut`, the walk stopped at its limit;
`unread`, counted trailers whose value named nothing readable; `found`,
whether a tracker item was named. -/
structure Walk where
  shallow : Bool
  cut : Bool
  unread : Nat
  found : Bool
  deriving DecidableEq, Repr

/-- What the walk left over: the history past a boundary, the history past
the limit, and each unread trailer. The commits read are judged and leave
nothing. -/
def Walk.members (w : Walk) : List Member :=
  (if w.shallow then [Member.remainder] else []) ++
    (if w.cut then [Member.remainder] else []) ++
    List.replicate w.unread Member.remainder

/-- "Is there a tracker item for this record": a search over the walk. -/
def tracked (w : Walk) : Tri := search (whole w.members) w.found

/-- A tracker item found is found in any walk, whole or not. -/
theorem tracked_witness (w : Walk) (h : w.found = true) : tracked w = .yes := by
  simp [tracked, search, h]

/-- A walk with nothing left over that found nothing says none. -/
theorem whole_walk_none (w : Walk) (hs : w.shallow = false) (hc : w.cut = false)
    (hu : w.unread = 0) (hf : w.found = false) : tracked w = .no := by
  simp [tracked, search, whole, remainder, Walk.members, hs, hc, hu, hf]

/-- Law U: "no tracker item" is said only over a walk with nothing left
over. -/
theorem no_tracker_needs_whole (w : Walk) (h : tracked w = .no) : whole w.members = true :=
  absence_needs_whole _ _ h

/-- A shallow clone never says there is no tracker item. -/
theorem shallow_never_none (w : Walk) (h : w.shallow = true) : tracked w ≠ .no := by
  intro hn
  have := no_tracker_needs_whole w hn
  simp [whole, remainder, Walk.members, h] at this

/-- A walk cut at its limit never says there is no tracker item. -/
theorem cut_never_none (w : Walk) (h : w.cut = true) : tracked w ≠ .no := by
  intro hn
  have := no_tracker_needs_whole w hn
  simp [whole, remainder, Walk.members, h] at this

/-- A counted trailer whose value named nothing readable leaves "none"
untold. -/
theorem unread_never_none (w : Walk) (h : 0 < w.unread) : tracked w ≠ .no := by
  intro hn
  have := no_tracker_needs_whole w hn
  simp only [whole, remainder, Walk.members, List.countP_append, beq_iff_eq] at this
  have hr : (List.replicate w.unread Member.remainder).countP (· = Member.remainder) = w.unread := by
    simp [List.countP_replicate]
  omega

end Calculus.History

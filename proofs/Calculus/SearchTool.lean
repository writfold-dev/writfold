import Calculus.ReadTool
/-!
# Search is one look at a page (#1734, #1744)

The cursor is in the call. The performer supplies the rows, skipped counts
and cut; the model cannot establish that a directory walk found every file.
-/
namespace Calculus.SearchTool
open Calculus.Term

inductive Query where
  | paths (glob : String)
  | text (pattern : String) (regex : Bool) (glob : Option String)

structure Request where
  root : String
  query : Query
  offset : Nat
  limit : Nat

structure Page where
  rows : List String
  skipped : Cover.Skipped
  cut : Nat

inductive Shown where
  | page (result : Page)
  | refused (reason : String)

/-- One call asks for one page, including when that page has a remainder. -/
def next {Other Answer : Type} (call : Request) :
    List Shown → Step (Look.sig Request Other Answer Shown) := Look.next call

/-- A search returns precisely the observation of the requested page. In
particular it cannot silently follow a cursor or retry a refusal. -/
theorem search_exact {Other Answer W : Type}
    {m : Model (Look.sig Request Other Answer Shown) W} {g call fallback w ds r v}
    (h : Drives m g (next call) fallback 2 [] w ds r v) :
    ∃ ran, ds = [⟨.inl call, r, ran, w⟩] := Look.one_line h

/-- The accounting of a returned page is the existing search coverage. -/
def coverage (p : Page) := Cover.searchCover p.skipped p.cut

/-- A complete page accounts for all four reasons to skip and for the cut,
not just the matches that fit. -/
theorem page_complete (p : Page) : coverage p = .sound ↔
    (p.skipped.tooLarge = 0 ∧ p.skipped.notText = 0 ∧ p.skipped.unreadable = 0 ∧
      p.skipped.ignored = 0 ∧ p.cut = 0) := Cover.search_complete_iff p.skipped p.cut

/-- No search observation gives direct read credit. -/
def saw (recorded whole : Bool) : Shown → Bool
  | .page p => Cover.searchSaw (coverage p) recorded whole
  | .refused _ => false

/-- Even a recorded complete page cannot substitute for a file read. -/
theorem no_view (r : Shown) (recorded whole : Bool) : saw recorded whole r = false := by
  cases r with
  | page p => exact Cover.search_never_saw (coverage p) recorded whole
  | refused _ => rfl

end Calculus.SearchTool

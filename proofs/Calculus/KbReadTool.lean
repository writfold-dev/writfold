import Calculus.SkillTool
/-!
# The reading form of `kb` (#1734)

`Query` is supplied by the host after parsing and classification. For
Core this means an offered read that starts no checker. A verb's first
word alone cannot establish that contract: `impact --manifest` is not
such a query, and a checker may run even when the KB itself is read only.
This file neither repeats Core's verb table nor interprets a command line.
-/
namespace Calculus.KbReadTool
open Calculus.Term

/-- A file named by the query, in its working directory or in a cited repo. -/
inductive Named where
  | file (path : String)
  | cited (repo path : String)

/-- The complete parsed query, including any revision and narrowing, is
kept together with the session KB and the asking agent's own directory. -/
structure Request (Query : Type) where
  kb : String
  cwd : String
  query : Query
  named : List Named

inductive Shown where
  | rows (text : String) (exit : Nat) (coverage : Cover.Cover)
  | refused (reason : String)

variable {Query Other Answer W : Type}

/-- A record lookup asks once and never follows a returned command. -/
def next (call : Request Query) :
    List Shown → Step (Look.sig (Request Query) Other Answer Shown) := Look.next call

variable {m : Model (Look.sig (Request Query) Other Answer Shown) W}
  {g : Request Query ⊕ Other → Bool} {call : Request Query} {fallback r : Shown} {w v : W}
  {ds : List (Did (Look.sig (Request Query) Other Answer Shown) W)}

/-- One look names the full request, including the agent directory and
all named files. Exit, coverage and any refusal are returned as shown. -/
theorem kb_exact (h : Drives m g (next call) fallback 2 [] w ds r v) :
    ∃ ran, ds = [⟨.inl call, r, ran, w⟩] := Look.one_line h

/-- If the lookup and the refusal note leave the source records alone,
so does the tool. The index and session ledger need not be unchanged. -/
theorem keeps_records {Records : Type} (records : W → Records)
    (perform : ∀ a u, m.can (.inl call) u a → records (m.apply (.inl call) a u) = records u)
    (note : ∀ u, records (m.note (.inl call) u) = records u)
    (h : Drives m g (next call) fallback 2 [] w ds r v) : records v = records w :=
  Look.keeps records perform note h

end Calculus.KbReadTool

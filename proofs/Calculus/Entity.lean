import Calculus.Word
import Calculus.Evidence
import Calculus.Referent
/-!
# The sorts (RFC 2026-11-30-entity-specification-and-lifecycles, #268)

What Writfold's records are: the kinds of thing it stores or reads, the role
each plays in a history of work (PROV-DM's entity, activity, agent and
plan), how each is kept, and which sorts a record of each may name. No new
law: law U said of Writfold's own schemas (`laws/laws.toml`, `[[sort]]`,
checked by `laws/law_coverage.py`), and laws R and P said of the
references between records.

`Thing` (a sort; `Sort` is Lean's own word) is as coarse as the laws
need. The schema names and KB kinds map onto it in the register; this file
lists no schema.
-/
namespace Calculus

/-- What a thing is in a history of work: something with bytes, something
that happened, someone, or what something was done by (PROV-DM's kinds). -/
inductive Role where
  | entity | activity | agent | plan
  deriving DecidableEq, Repr

/-- How a sort is kept. -/
inductive Keeping where
  /-- Written once under a new name; a merge adds, never rewrites. -/
  | createNew
  /-- One file that only grows. -/
  | appended
  /-- One word in one file, changed in place; Git history is its log. -/
  | rewritten
  /-- Written by a person; Writfold writes no change to it. -/
  | authored
  /-- Rebuilt from the records; holds nothing they do not. -/
  | derived
  /-- This machine only, never a source of truth. -/
  | local
  /-- Bytes Writfold judges and does not keep. -/
  | external
  /-- A name inside another record; never a record of its own. -/
  | reported
  deriving DecidableEq, Repr

/-- The sorts. Two schemas that share role, keeping, references and
lifecycle are one sort. -/
inductive Thing where
  /-- A definition under `.writfold/`: a gate, a plan template, a mode, a
  rule, a tool, a skill, a profile, a store, a source kind. -/
  | definition
  /-- Bytes judged: a cited file at a revision, a repository, a payload. -/
  | subject
  /-- A KB document: an asset, a relationship, a dossier, a runbook. -/
  | document
  | decision
  | investigation
  | ticket
  /-- A run: its directory, manifest and write-once sidecar. -/
  | run
  /-- A write-once run state change (`writfold-run-state/1`, #1776). -/
  | runState
  /-- A plan event: a splice, a done or a skip. -/
  | planEvent
  | pin
  | invocation
  /-- A delivery candidate. -/
  | candidate
  /-- A gate, delivery or citation-check receipt. -/
  | receipt
  /-- An attestation, a waiver, a set-aside, a withdrawal. -/
  | statement
  /-- A checklist row. -/
  | row
  | observation
  | post
  /-- A session or guard event, appended on this machine. -/
  | event
  /-- The SQLite index and other derived files. -/
  | index
  /-- A queued call, a draft, a mark: work in hand, never a fact. -/
  | scratch
  /-- A person or a worker: only ever a reported name. -/
  | actor
  /-- An adoption of a done step's premise at a later revision (#327): a
  statement on the record beside the plan event it is about. -/
  | adoption
  /-- A report about the tool, drafted on this machine and rewritten as it
  moves (`Calculus.Life.report`, #878). -/
  | report
  /-- A driven sitting's inbox (`writfold-inbox/1`, #1081): local append-only
  messages, stops and answers beside a session's journal, never a fact. -/
  | inbox
  /-- Commit-seal line provenance (`writfold-provenance/1`, #1405): create-only
  record mapping a commit's changed hunks to session calls or rewritten-history hops. -/
  | provenance
  deriving DecidableEq, Repr

namespace Thing

/-- Every sort, once. -/
def all : List Thing :=
  [definition, subject, document, decision, investigation, ticket, run, runState, planEvent, pin,
   invocation, candidate, receipt, statement, row, observation, post, event, index, scratch,
   actor, adoption, report, inbox, provenance]

/-- The role each sort plays. A definition is a plan, an actor an agent,
a run and an event activities; everything else is an entity. -/
def role : Thing → Role
  | definition => .plan
  | run | event => .activity
  | actor => .agent
  | _ => .entity

/-- How each sort is kept. -/
def keeping : Thing → Keeping
  | definition | document => .authored
  | subject => .external
  | decision | investigation | ticket | report => .rewritten
  | run | runState | planEvent | pin | invocation | candidate | receipt | statement | row
    | observation | post | adoption | provenance => .createNew
  | event | scratch | inbox => .local
  | index => .derived
  | actor => .reported

/-- A record of this sort stands for something on an evidence class. -/
def evidence : Thing → Bool
  | planEvent | receipt | statement | row | observation => true
  | adoption => true
  | _ => false

/-- The other sorts a record of this sort may name. A definition naming
another definition (a skill its tools) is two levels deep and checked by
`compose::closure`; it is not an edge here. -/
def names : Thing → List Thing
  | document => [subject]
  | decision | investigation => [document, subject]
  | ticket | scratch => [document]
  | runState | pin | invocation => [run]
  | planEvent => [run, definition, receipt]
  | candidate => [invocation, run]
  | receipt => [definition, subject, run, candidate]
  | statement => [definition, run, candidate]
  | row => [definition, run, receipt, statement, observation]
  | observation => [run, subject]
  | post => [candidate, run]
  | adoption => [run, planEvent, document, decision, ticket]
  | provenance => [run, subject]
  | _ => []

/-- How far a sort is from the sorts that name nothing. -/
def rank : Thing → Nat
  | definition | subject | run | event | index | actor | report | inbox => 0
  | document | runState | pin | invocation | observation | provenance => 1
  | decision | investigation | ticket | scratch | candidate => 2
  | receipt | statement | post => 3
  | planEvent | row => 4
  | adoption => 5

/-- A sort names only sorts of lower rank. -/
theorem names_lower : ∀ s ∈ all, ∀ t ∈ s.names, t.rank < s.rank := by decide

/-- Every sort is listed in `all`. -/
theorem mem_all (s : Thing) : s ∈ all := by cases s <;> decide

/-- `s` reaches `t` through one or more references. -/
inductive Reaches : Thing → Thing → Prop where
  | step {s t : Thing} : t ∈ s.names → Reaches s t
  | trans {s t u : Thing} : Reaches s t → Reaches t u → Reaches s u

/-- A chain of references only goes down in rank. -/
theorem reaches_lower {s t : Thing} (h : Reaches s t) : t.rank < s.rank := by
  induction h with
  | step h => exact names_lower _ (mem_all _) _ h
  | trans _ _ h1 h2 => omega

/-- No sort names itself, directly or through others: references have no
cycle. -/
theorem names_acyclic (s : Thing) : ¬ Reaches s s := fun h => by
  have := reaches_lower h; omega

/-- An actor is never a record: it is a name some record reports (law S). -/
theorem agent_never_stored : ∀ s ∈ all, s.role = .agent → s.keeping = .reported := by decide

/-- A sort that stands for something on an evidence class is written once
or only grows: a new fact is a new record. -/
theorem evidence_never_rewritten :
    ∀ s ∈ all, s.evidence = true → s.keeping = .createNew ∨ s.keeping = .appended := by decide

/-- The lifecycle a sort's state moves along (law T, `Calculus.Life`):
none, a word Writfold does not judge (declared free), or a table. -/
inductive Table where
  | none | free | decision | run | candidate | report
  deriving DecidableEq, Repr

def life : Thing → Table
  | decision => .decision
  | run => .run
  | candidate => .candidate
  | report => .report
  | investigation | ticket => .free
  | _ => .none

/-- A definition has no states: a changed definition is a moved pin (3.1),
never a transition. -/
theorem definition_has_no_life : definition.life = .none := rfl

/-- A sort rewritten in place has a table of the changes Writfold writes,
or is declared free. -/
theorem rewritten_has_table : ∀ s ∈ all, s.keeping = .rewritten → s.life ≠ .none := by decide

end Thing

/-- Generation precedes use, said without a clock: a verdict told about
what a record names needs that thing found among what the reader holds. -/
theorem use_needs_generation {W ρ : Type} [DecidableEq ρ] (ws : Words W)
    (cs : List (Candidate ρ)) (f : Bool) (w : W)
    (h : settle ws (resolve cs).resolved f w ≠ ws.unknown) :
    ∃ r, resolve cs = .one r ∧ ∃ c ∈ cs, c.referent = some r := by
  cases hr : resolve cs with
  | one r =>
    obtain ⟨c, hc, _, hcr⟩ := resolve_one_mem hr
    exact ⟨r, rfl, c, hc, hcr⟩
  | ambiguous => exact absurd (by simp [hr, Resolution.resolved, settle]) h
  | none => exact absurd (by simp [hr, Resolution.resolved, settle]) h

/-- An obligation is answered only by a reference that grounds. -/
theorem evidence_needs_generation (w : Want) (cs : List Cited)
    (h : answered w cs = true) : ∃ c ∈ cs, c.grounds = true ∧ answers w c = true := by
  obtain ⟨c, hc, ha⟩ := (answered_iff_witness w cs).mp h
  refine ⟨c, hc, ?_, ha⟩
  cases hg : c.grounds
  · rw [answers_needs_ground w c hg] at ha; cases ha
  · rfl

end Calculus

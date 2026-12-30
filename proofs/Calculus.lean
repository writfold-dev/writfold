import Calculus.Word
import Calculus.Account
import Calculus.Evidence
import Calculus.Site
import Calculus.Scope
import Calculus.Referent
import Calculus.Knowledge
import Calculus.Entity
import Calculus.Life
import Calculus.Invariant
import Calculus.Gated
import Calculus.Adopted
import Calculus.Vocabulary
import Calculus.Counted
import Calculus.Kinds
import Calculus.Namespaces
import Calculus.Cited
import Calculus.Query
import Calculus.Ontology
import Calculus.Instance
import Calculus.Where
import Calculus.Hiding
import Calculus.History
import Calculus.Read
import Calculus.Turn
import Calculus.Budget
import Calculus.Compact
import Calculus.Instructions
import Calculus.Session
import Calculus.Batch
import Calculus.SitePolicy
import Calculus.Checkpoint
import Calculus.KindScope
-- Effect kernels (#455, #456, #468, #478)
import Calculus.Splice
import Calculus.Attempt
import Calculus.Load
import Calculus.Fleet
import Calculus.Crawl
import Calculus.StopScope
import Calculus.StopActor
import Calculus.Flow
import Calculus.ClosedDone
import Calculus.After
import Calculus.Census
import Calculus.AuditEnd
import Calculus.LeftMember
import Calculus.Grants
import Calculus.Model
import Calculus.Provider
import Calculus.Absent
import Calculus.Mail
import Calculus.Names
import Calculus.Task
import Calculus.Run
import Calculus.Retry
import Calculus.Approval
import Calculus.Mode
import Calculus.Work
import Calculus.Asked
import Calculus.Authority
import Calculus.ToolRoot
import Calculus.Stopped
import Calculus.Cover
import Calculus.Web
import Calculus.Commit
import Calculus.Report
import Calculus.OntologyCases
import Calculus.Inputs
import Calculus.Call
import Calculus.Extent
import Calculus.Listing
import Calculus.Defaults
import Calculus.RuleScope
import Calculus.Received
import Calculus.PlanFresh
import Calculus.Exits
import Calculus.Reroute
import Calculus.ExitHistory
import Calculus.ExitCapture
import Calculus.ExitInputs
import Calculus.ExitBinding
import Calculus.Drift
import Calculus.Conflict
import Calculus.AssetFields
import Calculus.Route
import Calculus.Receipt
import Calculus.Union
import Calculus.PlanPart
import Calculus.Author
import Calculus.Goal
import Calculus.GoalPlan
import Calculus.PlanSet
import Calculus.Which
import Calculus.GateAbout
import Calculus.Rule
import Calculus.Records
import Calculus.KindGraph

/-!
# The calculus (docs/rfcs/2026-11-27-calculus-in-lean.md)

A specification in plain Lean, independent of the Rust and its
translation: the words a judgment says and the laws they obey. No file
under `Calculus/` imports anything but `Calculus.*`; the proofs gate
refuses any other import. Kernels are linked to it from #206 on.
-/

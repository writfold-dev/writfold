----------------------------- MODULE HarnessFleet -----------------------------
(***************************************************************************)
(* A parent with several children running at once (#524): one step starts  *)
(* three children, one of them starts a grandchild, an operator may stop   *)
(* one child or interrupt the root, a mail may wait for a sibling, and the *)
(* process may crash at any moment and resume. `HarnessMail` stays the     *)
(* mail model; `HarnessBatch` the model of one agent's two calls. This one *)
(* is about the design (the subagents-and-tools RFC, "What must be         *)
(* formalized first"), not a refinement of the Rust: the kernels it leans  *)
(* on are `native::budget` (fuel reserved and refunded once, #525),        *)
(* `native::grants` (a child holds at most its parent, the write grant is  *)
(* lent, #478, #526) and `native::batch` (results join in call order).     *)
(*                                                                         *)
(* Agents: r (the root), a, b, c (its children, started by one step),      *)
(* g (a's child). A spawn call is open from its start until its result:    *)
(* for a child whose turn ended, `report`, `denied` or `unchecked` as the  *)
(* `subagent-return` site has said of it; `stopped` (the operator, an      *)
(* interrupt or an ended ancestor) or `uncertain` (a crash).               *)
(*                                                                         *)
(* A child's end and its result are two steps (#1821): the site judges in  *)
(* between, and the parent may be stopped before it has. A report nothing  *)
(* judged is still given, as `unchecked`, and the site's answer, if it     *)
(* comes before the parent's next request, takes its place.                *)
(* Denying the report while its parent waits ends that parent's turn and  *)
(* the work it owns (#1850). A late refusal changes only the result.       *)
(*                                                                         *)
(* Mutants (constants; each must fail the property named): JoinMode =      *)
(* "arrival" (JoinOrder), InterruptEnds = FALSE (NoOrphan), LendOnce =     *)
(* FALSE (OneWriter), GuardRefund = FALSE (BudgetConserved), GuardResolve  *)
(* = FALSE (OneResult), StopLocal = FALSE (StopIsLocal), ResumeKids = TRUE *)
(* (AfterCrash), DropEnded = TRUE (ReportKept: a cut between an end and    *)
(* its result loses the report), CountUnjudged = TRUE (CountsJudged).      *)
(*                                                                         *)
(* Sited: the agents whose report is judged in a step of its own, to pass  *)
(* or deny. The others' is passed as they end: with all four judged apart  *)
(* the liveness run does not end in its time limit.                        *)
(*                                                                         *)
(* A child may raise a permission request (#552) only if its spawn allowed *)
(* it: `a` and its child `g` may ask, `b` and `c` may not. A request is   *)
(* the agent's, in `box`, and goes when its agent ends at any depth.      *)
(* AskAny = TRUE (AskWithin) lets any live agent raise one; KeepBox = TRUE *)
(* (NoOrphanBox) keeps a request after its agent ended.                    *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS JoinMode, InterruptEnds, LendOnce, GuardRefund, GuardResolve,
          StopLocal, ResumeKids, AskAny, KeepBox, DropEnded, CountUnjudged, Sited

ASSUME JoinMode \in {"call", "arrival"}

Kids == {"a", "b", "c"}
Agents == {"r"} \cup Kids \cup {"g"}
Par == [x \in Agents |-> CASE x = "g" -> "a" [] x = "r" -> "r" [] OTHER -> "r"]
Desc == [x \in Agents |-> IF x = "a" THEN {"g"} ELSE {}]
Ask == [x \in Agents |-> CASE x = "a" -> 1 [] OTHER -> 2]
Idx == <<"a", "b", "c">>
Fuel0 == 4
Min(m, n) == IF m < n THEN m ELSE n

VARIABLES
  st,          \* none | live | ended
  how,         \* why an agent ended: report, stop, cascade, interrupt, crash
  res,         \* the result of its spawn call: none | report | denied | unchecked | stopped | uncertain
  verdict,     \* what `subagent-return` said of its report: none | pass | deny
  nres,        \* how many results its spawn call was given
  rootLive,    \* the root's turn is running
  phase,       \* run | crashed | resumed
  req,         \* the children's results as the root's next request carries them
  reqSent,
  fuelR,       \* the root's own fuel
  resv,        \* children whose reserved fuel is still out
  W,           \* the agents holding `write` on the tree
  pend,        \* mail waiting for a live sibling (at most one)
  bounced,     \* mail that came back to its sender
  disp,        \* how many times each agent was started
  gr,          \* each agent's grant level
  stopped,     \* the child the operator stopped
  intDone, crashDone,
  box,         \* the agents with a permission request open
  intChildBox  \* TRUE once Interrupt fired while a child or grandchild held an open box

vars == <<st, how, res, nres, rootLive, phase, req, reqSent, fuelR, resv, W, pend,
          bounced, disp, gr, stopped, intDone, crashDone, box, intChildBox, verdict>>

Live == {x \in Agents : st[x] = "live"} \cup (IF rootLive THEN {"r"} ELSE {})

Init ==
  /\ st = [x \in Agents |-> IF x = "r" THEN "live" ELSE "none"]
  /\ how = [x \in Agents |-> "none"] /\ res = [x \in Agents |-> "none"]
  /\ nres = [x \in Agents |-> 0] /\ rootLive = TRUE /\ phase = "run"
  /\ req = <<>> /\ reqSent = FALSE /\ fuelR = Fuel0 /\ resv = {}
  /\ W = {"r"} /\ pend = {} /\ bounced = {}
  /\ disp = [x \in Agents |-> IF x = "r" THEN 1 ELSE 0]
  /\ gr = [x \in Agents |-> IF x = "r" THEN 2 ELSE 0]
  /\ stopped = {} /\ intDone = FALSE /\ crashDone = FALSE /\ box = {}
  /\ intChildBox = FALSE
  /\ verdict = [x \in Agents |-> "none"]

(* One step starts the three children: fuel reserved, grants met, and the *)
(* write grant lent to the first that asks (a); the parent waits.          *)
Spawn ==
  /\ phase = "run" /\ rootLive /\ st["a"] = "none"
  /\ st' = [x \in Agents |-> IF x \in Kids THEN "live" ELSE st[x]]
  /\ disp' = [x \in Agents |-> IF x \in Kids THEN 1 ELSE disp[x]]
  /\ gr' = [x \in Agents |-> IF x \in Kids THEN Min(Ask[x], gr["r"]) ELSE gr[x]]
  /\ fuelR' = fuelR - 3 /\ resv' = Kids
  /\ W' = IF LendOnce THEN {"a"} ELSE {"r", "a", "b"}
  /\ UNCHANGED <<how, res, nres, rootLive, phase, req, reqSent, pend, bounced,
                 stopped, intDone, crashDone, box, intChildBox, verdict>>

SpawnG ==
  /\ phase = "run" /\ rootLive /\ st["a"] = "live" /\ st["g"] = "none"
  /\ st' = [st EXCEPT !["g"] = "live"]
  /\ disp' = [disp EXCEPT !["g"] = 1]
  /\ gr' = [gr EXCEPT !["g"] = Min(Ask["g"], gr["a"])]
  /\ UNCHANGED <<how, res, nres, rootLive, phase, req, reqSent, fuelR, resv, W, pend,
                 bounced, stopped, intDone, crashDone, box, intChildBox, verdict>>

(* A parent whose turn still runs. *)
ParentRuns(x) == rootLive /\ (Par[x] = "r" \/ st[Par[x]] = "live")

(* What the parent is told of an ended child, by what the site has said. *)
Told(x) ==
  IF how[x] # "report" THEN "stopped"
  ELSE IF verdict[x] = "pass" \/ (verdict[x] = "none" /\ CountUnjudged) THEN "report"
  ELSE IF verdict[x] = "deny" THEN "denied"
  ELSE IF DropEnded THEN "stopped" ELSE "unchecked"

(* The agents in E end: mail waiting for one comes back to its sender, and *)
(* write returns to the root if it is running.                              *)
Ending(E, h, rl) ==
  /\ st' = [y \in Agents |-> IF y \in E THEN "ended" ELSE st[y]]
  /\ how' = [y \in Agents |-> IF y \in E THEN h[y] ELSE how[y]]
  /\ bounced' = bounced \cup {p \in pend : p[2] \in E /\ p[1] \notin E}
  /\ pend' = {p \in pend : p[1] \notin E /\ p[2] \notin E}
  /\ W' = (W \ E) \cup (IF (W \cap E) # {} /\ rl THEN {"r"} ELSE {})
  /\ rootLive' = rl
  /\ box' = IF KeepBox THEN box ELSE box \ (E \cup (IF rl THEN {} ELSE {"r"}))

LiveBelow(x) == {y \in {x} \cup Desc[x] : st[y] = "live"}

(* A child's turn ends: its descendants end with it. *)
Finish(x) ==
  /\ x # "r" /\ st[x] = "live" /\ rootLive /\ phase # "crashed"
  /\ Ending(LiveBelow(x), [y \in Agents |-> IF y = x THEN "report" ELSE "cascade"], TRUE)
  /\ verdict' = IF x \in Sited THEN verdict ELSE [verdict EXCEPT ![x] = "pass"]
  /\ UNCHANGED <<res, nres, phase, req, reqSent, fuelR, resv, disp, gr, stopped,
                 intDone, crashDone, intChildBox>>

(* The operator stops one child: it and its descendants end, nothing else. *)
Stop(x) ==
  /\ x \in Kids /\ st[x] = "live" /\ stopped = {} /\ rootLive /\ phase = "run"
  /\ LET E == IF StopLocal THEN LiveBelow(x)
              ELSE {y \in Agents : st[y] = "live" /\ y # "r"}
     IN Ending(E, [y \in Agents |-> IF y = x \/ ~StopLocal THEN "stop" ELSE "cascade"], TRUE)
  /\ stopped' = {x}
  /\ UNCHANGED <<res, nres, phase, req, reqSent, fuelR, resv, disp, gr, intDone, crashDone, intChildBox, verdict>>

(* The operator interrupts the root: its turn ends, and so do its children. *)
Interrupt ==
  /\ rootLive /\ ~intDone /\ phase = "run"
  /\ Ending(IF InterruptEnds THEN {y \in Agents : st[y] = "live" /\ y # "r"} ELSE {},
            [y \in Agents |-> "interrupt"], FALSE)
  /\ intDone' = TRUE
  /\ intChildBox' = (intChildBox \/ ((box \cap {"a", "g"}) # {}))
  /\ UNCHANGED <<res, nres, phase, req, reqSent, fuelR, resv, disp, gr, stopped, crashDone, verdict>>

(* The process dies at any moment: no child lives; nothing is recorded as *)
(* a result yet.                                                           *)
Crash ==
  /\ ~crashDone /\ phase = "run"
  /\ Ending({y \in Agents : st[y] = "live" /\ y # "r"}, [y \in Agents |-> "crash"], FALSE)
  /\ phase' = "crashed" /\ crashDone' = TRUE
  /\ W' = {} /\ pend' = {}
  /\ UNCHANGED <<res, nres, req, reqSent, fuelR, resv, disp, gr, stopped, intDone, intChildBox, verdict>>

(* Resume: a spawn call still open is uncertain, but for a child that had  *)
(* ended with a report; no child is started again (ResumeKids does: the   *)
(* mutant).                                                                *)
Resume ==
  /\ phase = "crashed"
  /\ phase' = "resumed" /\ rootLive' = TRUE
  /\ W' = {"r"}
  /\ LET open == {y \in Agents : y # "r" /\ st[y] # "none" /\ res[y] = "none"}
     IN /\ res' = [y \in Agents |-> IF y \in open
                                    THEN (IF how[y] = "report" THEN Told(y) ELSE "uncertain")
                                    ELSE res[y]]
        /\ nres' = [y \in Agents |-> IF y \in open THEN nres[y] + 1 ELSE nres[y]]
        /\ st' = [y \in Agents |-> IF ResumeKids /\ y \in open THEN "live" ELSE st[y]]
        /\ disp' = [y \in Agents |-> IF ResumeKids /\ y \in open THEN disp[y] + 1 ELSE disp[y]]
  /\ UNCHANGED <<how, req, reqSent, fuelR, resv, pend, bounced, gr, stopped, intDone, crashDone, box, intChildBox, verdict>>

(* If the root was waiting, end its turn and every live descendant. If a  *)
(* was waiting for g, a itself ends with a report to the root. As in      *)
(* Finish, a report outside Sited is passed at the end.                   *)
DeniedWhileWaiting(x) ==
  LET p == Par[x] IN
  /\ IF p = "r"
     THEN Ending(Live \ {"r"}, [y \in Agents |-> "denial"], FALSE)
     ELSE Ending(LiveBelow(p), [y \in Agents |-> IF y = p THEN "report" ELSE "cascade"], TRUE)
  /\ verdict' = [y \in Agents |-> CASE y = x -> "deny"
                                  [] y = p /\ p # "r" /\ p \notin Sited -> "pass"
                                  [] OTHER -> verdict[y]]

(* `subagent-return` answers for an ended child: while the parent waits,  *)
(* or late, before the next request, over an `unchecked` result.           *)
Judge(x) ==
  /\ x # "r" /\ st[x] = "ended" /\ how[x] = "report" /\ verdict[x] = "none" /\ phase = "run"
  /\ (ParentRuns(x) /\ res[x] = "none") \/ (res[x] = "unchecked" /\ ~reqSent)
  /\ \E v \in {"pass", "deny"} :
       /\ IF v = "deny" /\ res[x] = "none"
          THEN DeniedWhileWaiting(x)
          ELSE /\ verdict' = [verdict EXCEPT ![x] = v]
               /\ UNCHANGED <<st, how, rootLive, W, pend, bounced, box>>
       /\ res' = IF res[x] = "unchecked"
                 THEN [res EXCEPT ![x] = IF v = "pass" THEN "report" ELSE "denied"]
                 ELSE res
  /\ UNCHANGED <<nres, phase, req, reqSent, fuelR, resv, disp, gr, stopped, intDone, crashDone, intChildBox>>

(* The host gives an ended child's spawn call its result, once. *)
Resolve(x) ==
  /\ x # "r" /\ st[x] = "ended" /\ how[x] # "crash" /\ phase # "crashed"
  /\ (res[x] = "none" \/ ~GuardResolve)
  \* While the parent runs, a report waits for its site.
  /\ ~(how[x] = "report" /\ verdict[x] = "none" /\ ParentRuns(x))
  /\ res' = [res EXCEPT ![x] = Told(x)]
  /\ nres' = [nres EXCEPT ![x] = @ + 1]
  /\ UNCHANGED <<st, how, rootLive, phase, req, reqSent, fuelR, resv, W, pend, bounced,
                 disp, gr, stopped, intDone, crashDone, box, intChildBox, verdict>>

(* An ended child's unspent fuel goes back to the root, once. *)
Refund(x) ==
  /\ x \in Kids /\ st[x] = "ended" /\ phase # "crashed"
  /\ (x \in resv \/ ~GuardRefund)
  /\ fuelR' = fuelR + 1 /\ resv' = resv \ {x}
  /\ UNCHANGED <<st, how, res, nres, rootLive, phase, req, reqSent, W, pend, bounced,
                 disp, gr, stopped, intDone, crashDone, box, intChildBox, verdict>>

Resolved == st["a"] # "none" /\ \A k \in Kids : res[k] # "none"

(* The results reach the root's next request, in call order: all together *)
(* (the design), or as each arrives (JoinMode = "arrival").               *)
Release ==
  /\ rootLive /\ ~reqSent /\ Resolved /\ JoinMode = "call"
  /\ req' = Idx /\ reqSent' = TRUE
  /\ UNCHANGED <<st, how, res, nres, rootLive, phase, fuelR, resv, W, pend, bounced,
                 disp, gr, stopped, intDone, crashDone, box, intChildBox, verdict>>

Arrive(k) ==
  /\ rootLive /\ ~reqSent /\ JoinMode = "arrival"
  /\ res[k] # "none" /\ k \notin {req[i] : i \in DOMAIN req}
  /\ req' = Append(req, k) /\ reqSent' = (Len(req) + 1 = 3)
  /\ UNCHANGED <<st, how, res, nres, rootLive, phase, fuelR, resv, W, pend, bounced,
                 disp, gr, stopped, intDone, crashDone, box, intChildBox, verdict>>

(* Mail from a live child to a live sibling waits for it ... *)
Send(s, t) ==
  /\ s \in Kids /\ t \in Kids /\ s # t /\ st[s] = "live" /\ st[t] = "live" /\ pend = {}
  /\ pend' = {<<s, t>>}
  /\ UNCHANGED <<st, how, res, nres, rootLive, phase, req, reqSent, fuelR, resv, W,
                 bounced, disp, gr, stopped, intDone, crashDone, box, intChildBox, verdict>>

(* ... and is delivered with its next request, or comes back if it ends. *)
Deliver ==
  /\ \E p \in pend : st[p[2]] = "live"
  /\ pend' = {}
  /\ UNCHANGED <<st, how, res, nres, rootLive, phase, req, reqSent, fuelR, resv, W,
                 bounced, disp, gr, stopped, intDone, crashDone, box, intChildBox, verdict>>

(* A live agent raises a permission request, only if its spawn allowed it. *)
CanAsk == {"r", "a", "g"}
Raise(x) ==
  /\ st[x] = "live" /\ rootLive /\ phase = "run" /\ x \notin box
  /\ (x \in CanAsk \/ AskAny)
  /\ box' = box \cup {x}
  /\ UNCHANGED <<st, how, res, nres, rootLive, phase, req, reqSent, fuelR, resv, W, pend,
                 bounced, disp, gr, stopped, intDone, crashDone, intChildBox, verdict>>

Next ==
  \/ \E x \in Agents : Raise(x)
  \/ Spawn \/ SpawnG \/ Interrupt \/ Crash \/ Resume \/ Release \/ Deliver
  \/ \E x \in Agents : Finish(x) \/ Stop(x) \/ Judge(x) \/ Resolve(x) \/ Refund(x)
  \/ \E k \in Kids : Arrive(k)
  \/ \E s, t \in Kids : Send(s, t)

Spec == Init /\ [][Next]_vars
Fair == /\ \A x \in Agents : WF_vars(Finish(x)) /\ WF_vars(Judge(x)) /\ WF_vars(Resolve(x)) /\ WF_vars(Refund(x))
        /\ WF_vars(Resume) /\ WF_vars(Release) /\ WF_vars(Deliver)
        /\ \A k \in Kids : WF_vars(Arrive(k))
LiveSpec == Spec /\ Fair

TypeOK ==
  /\ st \in [Agents -> {"none", "live", "ended"}]
  /\ res \in [Agents -> {"none", "report", "denied", "unchecked", "stopped", "uncertain"}]
  /\ verdict \in [Agents -> {"none", "pass", "deny"}]
  /\ nres \in [Agents -> Nat] /\ fuelR \in Nat /\ phase \in {"run", "crashed", "resumed"}
  /\ W \subseteq Agents /\ Cardinality(pend) <= 1 /\ box \subseteq Agents /\ intChildBox \in BOOLEAN

\* No agent is live unless the root runs, its parent is live and its spawn call is open.
NoOrphan ==
  \A x \in Agents \ {"r"} :
    st[x] = "live" => /\ rootLive /\ res[x] = "none"
                      /\ (Par[x] = "r" \/ st[Par[x]] = "live")

\* Every spawn call gets at most one result; with the request check, one by the time its parent moves on.
OneResult == \A x \in Agents : nres[x] <= 1
RequestNeedsAll == reqSent => \A k \in Kids : res[k] # "none"

\* Results reach the parent's next request in call order.
JoinOrder == \A i, j \in DOMAIN req : i < j => \E p, q \in 1..3 : req[i] = Idx[p] /\ req[j] = Idx[q] /\ p < q

\* At most one live agent holds write on the tree.
OneWriter == Cardinality(W \cap Live) <= 1

\* A child holds at most what its parent holds.
GrantsNarrow == \A x \in Agents \ {"r"} : st[x] # "none" => gr[x] <= gr[Par[x]]

\* Fuel reserved for children plus the parent's own never exceeds what it held.
BudgetConserved == fuelR + Cardinality(resv) <= Fuel0

\* Stopping a child ends that child and its descendants only.
StopIsLocal ==
  \A y \in Agents : /\ (how[y] = "stop" => y \in stopped)
                    /\ (how[y] = "cascade" => how[Par[y]] \in {"stop", "report", "cascade"})

\* A child that ended with its report is never told as stopped or unknown.
ReportKept == \A x \in Agents : how[x] = "report" => res[x] \notin {"stopped", "uncertain"}
\* Only a report the site passed counts as one.
CountsJudged == \A x \in Agents : res[x] = "report" => verdict[x] = "pass"
\* A report the site denied is told as denied.
DeniedToldDenied == \A x \in Agents : (verdict[x] = "deny" /\ res[x] # "none") => res[x] = "denied"

\* Before Resolve, a denial has already ended the waiting parent's turn.
DenialEndsParent == \A x \in Agents : (verdict[x] = "deny" /\ res[x] = "none") => ~ParentRuns(x)

\* After a crash no child is live, every open spawn call is uncertain, nobody was started twice.
AfterCrash ==
  /\ phase # "run" => \A x \in Agents \ {"r"} : st[x] # "live"
  /\ phase = "resumed" => \A x \in Agents \ {"r"} :
       st[x] # "none" => (res[x] # "none" /\ (how[x] = "crash" => res[x] = "uncertain"))
StartedOnce == \A x \in Agents : disp[x] <= 1

\* A request is raised only for an agent that may ask, and never outlives its agent.
AskWithin == box \subseteq CanAsk
NoOrphanBox == \A x \in box : x \in Live

\* Mail never waits for an ended agent.
NoMailToEnded == \A p \in pend : st[p[2]] = "live" /\ st[p[1]] = "live"

\* Liveness: every spawn call ends, given that every dispatched tool call returns (the fair Finish).
CallsEnd == \A x \in Agents \ {"r"} : [](st[x] = "live" => <>(res[x] # "none"))

\* Probes (each is reachable, so these must be violated): a bounced mail; a child that finishes while the root is interrupted.
ProbeDenialCascade == ~(verdict["b"] = "deny" /\ how["a"] = "denial" /\ how["g"] = "denial")
ProbeBounce == bounced = {}
ProbeUnchecked == \A x \in Agents : res[x] # "unchecked"
ProbeFinishWhileInterrupt == ~(intDone /\ \E x \in Kids : how[x] = "report" /\ res[x] = "none")
ProbeChildBoxInterrupt == ~intChildBox
=============================================================================

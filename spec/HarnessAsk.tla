------------------------------ MODULE HarnessAsk ------------------------------
(***************************************************************************)
(* The operator queue of the harness (#545; RFC                            *)
(* docs/rfcs/2026-12-18-operator-decisions.md, "Protocol model").          *)
(*                                                                         *)
(* Two agents, each with one question and one permission request (four     *)
(* requests: 1 and 3 are questions, 2 and 4 permission requests, owned by  *)
(* agents 1 and 2). A request is raised by its agent and waits in one      *)
(* queue. The box shows every waiting request, a tab each (#966), and the  *)
(* operator answers them in any order (once, for the session, or by        *)
(* refusing or dismissing). An answer is a message that names its request  *)
(* and may arrive late or twice. It is applied only to the open request it *)
(* names; the others stay, in their order. A permission request is raised  *)
(* only for a call the pre-tool site asked about: a call a rule denied is  *)
(* refused without a box. An approval names one call and is spent by one   *)
(* dispatch. An agent may be stopped while its request waits: its requests *)
(* are withdrawn. The session may crash and resume: what was open or queued *)
(* is closed, never shown again, and no session approval by a command's    *)
(* words is in force after resume. The operator may switch the mode at any  *)
(* time (#1296); a switch answers no waiting request, spends no approval   *)
(* and stops no call.                                                      *)
(*                                                                         *)
(* "Session approval" here is the one by words (`session`). An approval of  *)
(* read-only folders (#981, the approvals-by-reach RFC) is kept over a     *)
(* resume, because its answer is replayed from the journal; it is not in   *)
(* this model, and engine tests hold it                                    *)
(* (`a_resume_keeps_the_folders_and_forget_drops_them`).                   *)
(*                                                                         *)
(* Mutants (each must fail): AnswerByPlace (an answer goes to whatever is  *)
(* in front when it arrives), TakeAhead (an answer also drops every request *)
(* ahead of the one it names), Preempt (a new request goes to the front),  *)
(* ReuseApproval (an approval is not spent), AskOnDeny (a denied call asks *)
(* the operator and an approval dispatches it), KeepOnStop (a stopped      *)
(* agent's requests stay), ReopenOnResume (resume shows the queue again),  *)
(* KeepOnResume (resume keeps the session approval), SwitchAnswers (a      *)
(* switch to a looser mode approves what waits), AuthorWithoutAnswer (a    *)
(* held call files as operator), AnswerWithoutKey (a session approval or   *)
(* open mode answers the box with witness `answer`), TypedFromText (a      *)
(* `/kb` line inside a paste or queued text is taken as sent),             *)
(* PassOnPublish (a program answer passes on a publish request, #1084),    *)
(* SessionAbsent (a session approval is taken with no operator, #1084),    *)
(* TakeLate (a late answer after deadline still approves, #1084),          *)
(* BothApplied (two racing answerers both apply to one request, #1084).    *)
(* Probes (each must report a violation: the state is reachable):          *)
(* LateAnswer, OutOfOrder, StopWhileOpen, SessionApproved, ClosedByResume, *)
(* SwitchWhileOpen.                                                        *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS MaxCrashes, MaxDispatch, MaxReplays, MaxNet,
          AnswerByPlace, TakeAhead, Preempt, ReuseApproval, AskOnDeny, KeepOnStop,
          ReopenOnResume, KeepOnResume, SwitchAnswers, MaxSwitches,
          AuthorWithoutAnswer, AnswerWithoutKey, TypedFromText,
          Present, MaxExpires, PassOnPublish, SessionAbsent, TakeLate, BothApplied

Reqs == 1..4
Agents == {1, 2}
Owner(r) == (r + 1) \div 2
IsPerm(r) == r % 2 = 0
KindOf(r) == IF r = 2 THEN "network" ELSE "publish"
Relayable(k) == k = "network"
Throughs == IF Present THEN {"terminal"} ELSE {"approvals", "program"}
Verdicts == {"once", "session", "refuse"}
Approves(v) == v \in {"once", "session"}
Final == {"answered", "refused", "withdrawn", "closed", "expired"}
\* Which modes they are is Core's (#1296); here only that a looser one
\* answers nothing, and that a resume is never open.
Modes == {"auto", "open"}

Passes(r, v, th) ==
  IF v = "refuse" THEN TRUE
  ELSE IF v = "session" THEN
    IF th = "terminal" /\ (Present \/ SessionAbsent) THEN TRUE
    ELSE IF th # "terminal" /\ SessionAbsent THEN TRUE
    ELSE FALSE
  ELSE \* v = "once"
    IF th \in {"terminal", "approvals"} THEN TRUE
    ELSE Relayable(KindOf(r)) \/ (PassOnPublish /\ KindOf(r) = "publish")

VARIABLES
  up,         \* the session is running (FALSE between a crash and its resume)
  rstate,     \* per request: "idle", "queued", "answered", "refused", "withdrawn", "closed", "expired"
  queue,      \* the requests waiting for the operator, in order; each has a tab
  net,        \* answers on their way: records [id, v, th]
  last,       \* the answer delivered last (a late duplicate of it may arrive), or none
  ended,      \* per agent: its turn ended
  cstate,     \* per agent: its permission call: "none", "waiting", "approved", "dispatched", "refused"
  denied,     \* per agent: a rule denied its call
  approval,   \* per agent: an approval of its call is held
  disp,       \* per agent: how often its call was dispatched
  session,    \* a session approval by a command's words is in force
  closedSet,  \* ghost: requests open, queued or answered at some crash
  misapplied, \* ghost: an answer was applied to a request it did not name
  staleDropped, outOfOrder, withdrewOpen, closedByResume, \* ghost, for the probes
  crashes, replays,
  mode,       \* the mode in force
  switches,   \* how often it was switched
  switchedOpen, \* ghost: a switch happened while a request waited
  boxKey,     \* per agent: permission box was answered yes by a key on that box (#1717)
  author,     \* per agent: witness of a filed statement: "none", "model", "answer" (#1717)
  typedAuthor, \* witness of a typed /kb command: "none" or "typed" (#1717)
  typedFromSent, \* ghost: the typed command line was sent by the operator (#1717)
  expires,    \* how many requests expired at their deadline (#1084)
  expiredSet, \* ghost: requests closed by deadline expiry (#1084)
  passedThrough, \* per request: path of the applied answer (#1084)
  appliedCount   \* per request: how many answers were applied (#1084)

vars == <<up, rstate, queue, net, last, ended, cstate, denied, approval, disp, session,
          closedSet, misapplied, staleDropped, withdrewOpen, closedByResume,
          crashes, replays, outOfOrder, mode, switches, switchedOpen,
          boxKey, author, typedAuthor, typedFromSent,
          expires, expiredSet, passedThrough, appliedCount>>

NoAnswer == [id |-> 0, v |-> "none", th |-> "none"]
Range(s) == {s[i] : i \in DOMAIN s}
Shown == Range(queue)

TypeOK ==
  /\ up \in BOOLEAN
  /\ rstate \in [Reqs -> {"idle", "queued"} \cup Final]
  /\ queue \in Seq(Reqs)
  /\ net \subseteq [id : Reqs, v : Verdicts, th : Throughs]
  /\ last \in [id : Reqs \cup {0}, v : Verdicts \cup {"none"}, th : Throughs \cup {"none"}]
  /\ ended \in [Agents -> BOOLEAN]
  /\ cstate \in [Agents -> {"none", "waiting", "approved", "dispatched", "refused"}]
  /\ disp \in [Agents -> 0..MaxDispatch]
  /\ boxKey \in [Agents -> BOOLEAN]
  /\ author \in [Agents -> {"none", "model", "answer"}]
  /\ typedAuthor \in {"none", "typed"}
  /\ typedFromSent \in BOOLEAN
  /\ expires \in 0..MaxExpires
  /\ expiredSet \subseteq Reqs
  /\ passedThrough \in [Reqs -> {"none", "terminal", "approvals", "program"}]
  /\ appliedCount \in [Reqs -> 0..2]

Init ==
  /\ up = TRUE
  /\ rstate = [r \in Reqs |-> "idle"]
  /\ queue = <<>>
  /\ net = {} /\ last = NoAnswer
  /\ ended = [a \in Agents |-> FALSE]
  /\ cstate = [a \in Agents |-> "none"]
  /\ denied = [a \in Agents |-> FALSE]
  /\ approval = [a \in Agents |-> FALSE]
  /\ disp = [a \in Agents |-> 0]
  /\ session = FALSE
  /\ closedSet = {}
  /\ misapplied = FALSE /\ staleDropped = FALSE /\ withdrewOpen = FALSE
  /\ outOfOrder = FALSE
  /\ closedByResume = FALSE
  /\ crashes = 0 /\ replays = 0
  /\ mode = "auto" /\ switches = 0 /\ switchedOpen = FALSE
  /\ boxKey = [a \in Agents |-> FALSE]
  /\ author = [a \in Agents |-> "none"]
  /\ typedAuthor = "none"
  /\ typedFromSent = TRUE
  /\ expires = 0
  /\ expiredSet = {}
  /\ passedThrough = [r \in Reqs |-> "none"]
  /\ appliedCount = [r \in Reqs |-> 0]

Enqueue(r) == IF Preempt THEN <<r>> \o queue ELSE Append(queue, r)

(* An agent raises a question (only when an operator is present). *)
RaiseQuestion(r) ==
  /\ up /\ Present /\ ~IsPerm(r) /\ rstate[r] = "idle" /\ ~ended[Owner(r)]
  /\ rstate' = [rstate EXCEPT ![r] = "queued"]
  /\ queue' = Enqueue(r)
  /\ UNCHANGED <<outOfOrder, up, net, last, ended, cstate, denied, approval, disp, session, closedSet,
                 misapplied, staleDropped, withdrewOpen, closedByResume, crashes, replays, mode, switches, switchedOpen,
                 boxKey, author, typedAuthor, typedFromSent,
                 expires, expiredSet, passedThrough, appliedCount>>

(* An agent's call reaches the pre-tool site: it asks (a permission        *)
(* request is raised) or a rule denies it (no box).                        *)
RaisePermission(r, verdict) ==
  LET a == Owner(r) IN
  /\ up /\ IsPerm(r) /\ rstate[r] = "idle" /\ ~ended[a]
  /\ denied' = [denied EXCEPT ![a] = (verdict = "deny")]
  /\ IF verdict = "ask" \/ AskOnDeny
       THEN /\ rstate' = [rstate EXCEPT ![r] = "queued"]
            /\ queue' = Enqueue(r)
            /\ cstate' = [cstate EXCEPT ![a] = "waiting"]
       ELSE /\ rstate' = [rstate EXCEPT ![r] = "refused"]
            /\ queue' = queue
            /\ cstate' = [cstate EXCEPT ![a] = "refused"]
  /\ UNCHANGED <<outOfOrder, up, net, last, ended, approval, disp, session, closedSet, misapplied,
                 staleDropped, withdrewOpen, closedByResume, crashes, replays, mode, switches, switchedOpen,
                 boxKey, author, typedAuthor, typedFromSent,
                 expires, expiredSet, passedThrough, appliedCount>>

(* An answerer answers any waiting request via an available path `th`. *)
Answer(r, v, th) ==
  /\ up /\ r \in Shown /\ th \in Throughs
  /\ [id |-> r, v |-> v, th |-> th] \notin net /\ Cardinality(net) < MaxNet
  /\ net' = net \cup {[id |-> r, v |-> v, th |-> th]}
  /\ UNCHANGED <<outOfOrder, up, rstate, queue, last, ended, cstate, denied, approval, disp, session,
                 closedSet, misapplied, staleDropped, withdrewOpen, closedByResume,
                 crashes, replays, mode, switches, switchedOpen,
                 boxKey, author, typedAuthor, typedFromSent,
                 expires, expiredSet, passedThrough, appliedCount>>

(* A late duplicate of an answer that was already delivered. *)
Replay ==
  /\ up /\ last # NoAnswer /\ last \notin net /\ replays < MaxReplays /\ Cardinality(net) < MaxNet
  /\ net' = net \cup {last}
  /\ replays' = replays + 1
  /\ UNCHANGED <<outOfOrder, up, rstate, queue, last, ended, cstate, denied, approval, disp, session,
                 closedSet, misapplied, staleDropped, withdrewOpen, closedByResume, crashes, mode, switches, switchedOpen,
                 boxKey, author, typedAuthor, typedFromSent,
                 expires, expiredSet, passedThrough, appliedCount>>

(* A waiting request reaches its deadline in a sitting with no operator (#1084). *)
Expire(r) ==
  /\ up /\ ~Present /\ IsPerm(r) /\ rstate[r] = "queued" /\ expires < MaxExpires
  /\ expires' = expires + 1
  /\ queue' = SelectSeq(queue, LAMBDA x : x # r)
  /\ rstate' = [rstate EXCEPT ![r] = "expired"]
  /\ expiredSet' = expiredSet \cup {r}
  /\ cstate' = [cstate EXCEPT ![Owner(r)] = "refused"]
  /\ approval' = [approval EXCEPT ![Owner(r)] = FALSE]
  /\ UNCHANGED <<outOfOrder, up, net, last, ended, denied, disp, session, closedSet, misapplied,
                 staleDropped, withdrewOpen, closedByResume, crashes, replays, mode, switches, switchedOpen,
                 boxKey, author, typedAuthor, typedFromSent, passedThrough, appliedCount>>

(* An answer arrives. It is applied only to the open request it names,     *)
(* and only if `Passes` admits its verdict on its path.                    *)
Named(m) == IF AnswerByPlace THEN Head(queue) ELSE m.id

(* The queue without the request taken; TakeAhead also loses those ahead.  *)
Without(h) ==
  LET at == CHOOSE i \in DOMAIN queue : queue[i] = h IN
  IF TakeAhead THEN SubSeq(queue, at + 1, Len(queue))
  ELSE SelectSeq(queue, LAMBDA r : r # h)

Deliver(m) ==
  /\ up /\ m \in net
  /\ net' = net \ {m}
  /\ last' = m
  /\ IF queue # <<>> /\ (AnswerByPlace \/ m.id \in Range(queue))
       THEN LET h == Named(m) a == Owner(h) IN
            IF IsPerm(h) /\ ~Passes(h, m.v, m.th)
              THEN /\ staleDropped' = TRUE
                   /\ UNCHANGED <<queue, rstate, cstate, approval, boxKey, session,
                                  misapplied, outOfOrder, passedThrough, appliedCount>>
              ELSE /\ queue' = Without(h)
                   /\ outOfOrder' = (outOfOrder \/ h # Head(queue))
                   /\ rstate' = [rstate EXCEPT ![h] = IF Approves(m.v) THEN "answered" ELSE "refused"]
                   /\ misapplied' = (misapplied \/ m.id # h)
                   /\ passedThrough' = [passedThrough EXCEPT ![h] = m.th]
                   /\ appliedCount' = [appliedCount EXCEPT ![h] = @ + 1]
                   /\ IF IsPerm(h) /\ cstate[a] = "waiting"
                        THEN IF Approves(m.v)
                               THEN /\ cstate' = [cstate EXCEPT ![a] = "approved"]
                                    /\ approval' = [approval EXCEPT ![a] = TRUE]
                                    /\ boxKey' = [boxKey EXCEPT ![a] = (m.th \in {"terminal", "approvals"})]
                                    /\ session' = (session \/ m.v = "session")
                               ELSE /\ cstate' = [cstate EXCEPT ![a] = "refused"]
                                    /\ UNCHANGED <<approval, boxKey, session>>
                        ELSE UNCHANGED <<cstate, approval, boxKey, session>>
                   /\ UNCHANGED staleDropped
     ELSE IF TakeLate /\ m.id \in expiredSet /\ Passes(m.id, m.v, m.th) /\ Approves(m.v)
       THEN LET h == m.id a == Owner(h) IN
            /\ rstate' = [rstate EXCEPT ![h] = "answered"]
            /\ cstate' = [cstate EXCEPT ![a] = "approved"]
            /\ approval' = [approval EXCEPT ![a] = TRUE]
            /\ passedThrough' = [passedThrough EXCEPT ![h] = m.th]
            /\ appliedCount' = [appliedCount EXCEPT ![h] = @ + 1]
            /\ UNCHANGED <<queue, boxKey, session, misapplied, outOfOrder, staleDropped>>
     ELSE IF BothApplied /\ m.id \notin Range(queue) /\ rstate[m.id] = "answered"
             /\ Passes(m.id, m.v, m.th) /\ Approves(m.v) /\ m.th # passedThrough[m.id]
       THEN LET h == m.id a == Owner(h) IN
            /\ appliedCount' = [appliedCount EXCEPT ![h] = @ + 1]
            /\ approval' = [approval EXCEPT ![a] = TRUE]
            /\ UNCHANGED <<queue, rstate, cstate, boxKey, session, misapplied,
                           outOfOrder, staleDropped, passedThrough>>
     ELSE /\ staleDropped' = TRUE
          /\ UNCHANGED <<queue, rstate, cstate, approval, boxKey, session,
                         misapplied, outOfOrder, passedThrough, appliedCount>>
  /\ UNCHANGED <<up, ended, denied, disp, closedSet, withdrewOpen, closedByResume,
                 crashes, replays, mode, switches, switchedOpen, author, typedAuthor, typedFromSent,
                 expires, expiredSet>>

(* An approved call is dispatched; the approval is spent. *)
Dispatch(a) ==
  /\ up /\ approval[a] /\ ~ended[a] /\ disp[a] < MaxDispatch
  /\ disp' = [disp EXCEPT ![a] = @ + 1]
  /\ approval' = [approval EXCEPT ![a] = IF ReuseApproval THEN TRUE ELSE FALSE]
  /\ cstate' = [cstate EXCEPT ![a] = "dispatched"]
  /\ author' = [author EXCEPT ![a] = IF boxKey[a] THEN "answer" ELSE "model"]
  /\ UNCHANGED <<outOfOrder, up, rstate, queue, net, last, ended, denied, session, closedSet, misapplied,
                 staleDropped, withdrewOpen, closedByResume, crashes, replays, mode, switches, switchedOpen,
                 boxKey, typedAuthor, typedFromSent,
                 expires, expiredSet, passedThrough, appliedCount>>

(* Mutant (#1717): a held call files a statement with witness `answer`     *)
(* without its box being answered yes.                                     *)
FileWithoutAnswer(a) ==
  /\ up /\ AuthorWithoutAnswer /\ cstate[a] = "waiting" /\ author[a] = "none"
  /\ author' = [author EXCEPT ![a] = "answer"]
  /\ UNCHANGED <<outOfOrder, up, rstate, queue, net, last, ended, cstate, denied, approval, disp, session,
                 closedSet, misapplied, staleDropped, withdrewOpen, closedByResume, crashes, replays,
                 mode, switches, switchedOpen, boxKey, typedAuthor, typedFromSent,
                 expires, expiredSet, passedThrough, appliedCount>>

(* Mutant (#1717): a session approval or loose mode answers the box with   *)
(* witness `answer` without a key on that box.                             *)
FileViaBypass(a) ==
  /\ up /\ AnswerWithoutKey /\ cstate[a] = "waiting" /\ (session \/ mode = "open") /\ author[a] = "none"
  /\ cstate' = [cstate EXCEPT ![a] = "dispatched"]
  /\ author' = [author EXCEPT ![a] = "answer"]
  /\ UNCHANGED <<outOfOrder, up, rstate, queue, net, last, ended, denied, approval, disp, session,
                 closedSet, misapplied, staleDropped, withdrewOpen, closedByResume, crashes, replays,
                 mode, switches, switchedOpen, boxKey, typedAuthor, typedFromSent,
                 expires, expiredSet, passedThrough, appliedCount>>

(* A `/kb` command line filed with witness `typed` (#1717). When           *)
(* TypedFromText is FALSE, only a line the operator sent can be typed; the *)
(* mutant also takes text inside a paste or queued message as sent.        *)
TypeCommand(fromSent) ==
  /\ up /\ Present /\ typedAuthor = "none" /\ (fromSent \/ TypedFromText)
  /\ typedAuthor' = "typed"
  /\ typedFromSent' = fromSent
  /\ UNCHANGED <<outOfOrder, up, rstate, queue, net, last, ended, cstate, denied, approval, disp, session,
                 closedSet, misapplied, staleDropped, withdrewOpen, closedByResume, crashes, replays,
                 mode, switches, switchedOpen, boxKey, author,
                 expires, expiredSet, passedThrough, appliedCount>>

(* An agent's turn ends (the operator stops it, or it finishes). *)
Stop(a) ==
  /\ up /\ ~ended[a]
  /\ ended' = [ended EXCEPT ![a] = TRUE]
  /\ IF KeepOnStop
       THEN /\ queue' = queue
            /\ rstate' = rstate
            /\ withdrewOpen' = withdrewOpen
       ELSE /\ queue' = SelectSeq(queue, LAMBDA r : Owner(r) # a)
            /\ rstate' = [r \in Reqs |->
                 IF rstate[r] = "queued" /\ Owner(r) = a THEN "withdrawn" ELSE rstate[r]]
            /\ withdrewOpen' = (withdrewOpen \/ (queue # <<>> /\ Owner(Head(queue)) = a))
  /\ approval' = [approval EXCEPT ![a] = FALSE]
  /\ cstate' = [cstate EXCEPT ![a] = IF @ \in {"waiting", "approved"} THEN "refused" ELSE @]
  /\ UNCHANGED <<outOfOrder, up, net, last, denied, disp, session, closedSet, misapplied, staleDropped,
                 closedByResume, crashes, replays, mode, switches, switchedOpen,
                 boxKey, author, typedAuthor, typedFromSent,
                 expires, expiredSet, passedThrough, appliedCount>>

(* The session crashes: everything it held in memory is gone. Answers in   *)
(* flight may still arrive after the resume.                               *)
Crash ==
  /\ up /\ crashes < MaxCrashes
  /\ up' = FALSE
  /\ crashes' = crashes + 1
  /\ closedSet' = closedSet \cup {r \in Reqs : rstate[r] \in {"queued", "answered", "refused"}}
  /\ UNCHANGED <<outOfOrder, rstate, queue, net, last, ended, cstate, denied, approval, disp, session,
                 misapplied, staleDropped, withdrewOpen, closedByResume, replays, mode, switches, switchedOpen,
                 boxKey, author, typedAuthor, typedFromSent,
                 expires, expiredSet, passedThrough, appliedCount>>

(* The session resumes from its journal: a request that was open or        *)
(* queued is closed and never shown again; no approval is in force.        *)
Resume ==
  /\ ~up
  /\ up' = TRUE
  /\ IF ReopenOnResume
       THEN /\ queue' = queue
            /\ rstate' = rstate
            /\ closedByResume' = closedByResume
       ELSE /\ queue' = <<>>
            /\ rstate' = [r \in Reqs |-> IF rstate[r] = "queued" THEN "closed" ELSE rstate[r]]
            /\ closedByResume' = (closedByResume \/ queue # <<>>)
  /\ session' = IF KeepOnResume THEN session ELSE FALSE
  /\ mode' = IF mode = "open" THEN "auto" ELSE mode
  /\ approval' = [a \in Agents |-> FALSE]
  /\ cstate' = [a \in Agents |-> IF cstate[a] \in {"waiting", "approved"}
                                   /\ ~ReopenOnResume THEN "refused" ELSE cstate[a]]
  /\ UNCHANGED <<outOfOrder, net, last, ended, denied, disp, closedSet, misapplied, staleDropped,
                 withdrewOpen, crashes, replays, switches, switchedOpen,
                 boxKey, author, typedAuthor, typedFromSent,
                 expires, expiredSet, passedThrough, appliedCount>>

(* The operator switches the mode (Shift+Tab or /mode). Nothing else of    *)
(* the session moves; the mutant lets a looser mode answer what waits.     *)
Switch(m) ==
  /\ up /\ Present /\ m # mode /\ switches < MaxSwitches
  /\ mode' = m /\ switches' = switches + 1
  /\ switchedOpen' = (switchedOpen \/ queue # <<>>)
  /\ IF SwitchAnswers /\ m = "open"
       THEN /\ queue' = <<>>
            /\ rstate' = [r \in Reqs |-> IF rstate[r] = "queued" THEN "answered" ELSE rstate[r]]
            /\ approval' = [a \in Agents |-> approval[a] \/ cstate[a] = "waiting"]
            /\ cstate' = [a \in Agents |-> IF cstate[a] = "waiting" THEN "approved" ELSE cstate[a]]
       ELSE UNCHANGED <<queue, rstate, approval, cstate>>
  /\ UNCHANGED <<outOfOrder, up, net, last, ended, denied, disp, session, closedSet, misapplied,
                 staleDropped, withdrewOpen, closedByResume, crashes, replays,
                 boxKey, author, typedAuthor, typedFromSent,
                 expires, expiredSet, passedThrough, appliedCount>>

Next ==
  \/ \E r \in Reqs : RaiseQuestion(r)
  \/ \E r \in Reqs, vd \in {"ask", "deny"} : RaisePermission(r, vd)
  \/ \E r \in Reqs, v \in Verdicts, th \in Throughs : Answer(r, v, th)
  \/ Replay
  \/ \E r \in Reqs : Expire(r)
  \/ \E m \in net : Deliver(m)
  \/ \E a \in Agents : Dispatch(a)
  \/ \E a \in Agents : FileWithoutAnswer(a)
  \/ \E a \in Agents : FileViaBypass(a)
  \/ \E fs \in BOOLEAN : TypeCommand(fs)
  \/ \E a \in Agents : Stop(a)
  \/ Crash
  \/ Resume
  \/ \E m \in Modes : Switch(m)

Spec == Init /\ [][Next]_vars

\* The operator keeps answering: the request in front is answered and delivered, a
\* resume happens, an approved call is dispatched.
Fair ==
  /\ WF_vars(queue # <<>> /\ (\E v \in Verdicts, th \in Throughs : Answer(Head(queue), v, th)))
  /\ WF_vars(\E m \in net : Deliver(m))
  /\ WF_vars(Resume)
LiveSpec == Spec /\ Fair

(* ------------------------------ Invariants ------------------------------ *)

\* An answer is applied only to the open request it names.
AnswerIsNamed == ~misapplied

\* An answer takes its request and leaves the others, in their order.
OnlyNamedLeaves ==
  [][ \A m \in net : (m \notin net' /\ queue' # queue)
        => queue' = SelectSeq(queue, LAMBDA r : r # m.id) ]_vars

\* The request in front changes only by its answer, its expiry or its agent's end.
FrontStable ==
  [][ (queue # <<>> /\ queue' # <<>> /\ Head(queue') # Head(queue))
        => (rstate'[Head(queue)] \in {"answered", "refused", "expired"}
            \/ (rstate'[Head(queue)] = "withdrawn" /\ ended'[Owner(Head(queue))])) ]_vars

ApprovalOnce == \A a \in Agents : disp[a] <= 1

DenyStays == \A a \in Agents : denied[a] => disp[a] = 0

NoOrphanBox == \A r \in Range(queue) : ~ended[Owner(r)]

NeverReasked == up => (Range(queue) \cap closedSet = {})

\* Law W (#1717): a statement filed with witness `answer` belongs to a call
\* whose box was answered yes by a key on that box.
OperatorNeedsAnswer == \A a \in Agents : author[a] = "answer" => boxKey[a]

\* Law W (#1717): a statement filed with witness `typed` is a command line
\* the operator sent.
TypedIsSent == (typedAuthor = "typed") => typedFromSent

\* #1084: a yes passed on through the calling program is only for a kind in the closed list.
PassedOnWithinList ==
  \A r \in Reqs : (IsPerm(r) /\ rstate[r] = "answered" /\ passedThrough[r] = "program")
    => Relayable(KindOf(r))

\* #1084: with no operator present, no session approval is ever taken.
NeverSessionAbsent == (~Present) => ~session

\* #1084: after the deadline, the call is refused and a late answer changes nothing.
ExpiredRefused ==
  \A r \in expiredSet :
    rstate[r] = "expired" /\ cstate[Owner(r)] = "refused" /\ disp[Owner(r)] = 0

\* #1084: two racing answerers apply at most one answer per request.
OneAnswerOneCall == \A r \in Reqs : appliedCount[r] <= 1

ResumeHoldsNothing == [][ (~up /\ up') => ~session' ]_vars

\* A switch of mode answers no waiting request and spends no approval.
SwitchAnswersNothing ==
  [][ (up /\ mode' # mode) => UNCHANGED <<queue, rstate, net, cstate, approval, disp, session>> ]_vars

\* A resume is never open.
ResumeNeverOpen == [][ (~up /\ up') => mode' # "open" ]_vars

\* If the operator keeps answering, every request is answered or withdrawn.
AllSettled == \A r \in Reqs : (rstate[r] = "queued") ~> (rstate[r] \in Final)

(* ------------------------------ Probes ---------------------------------- *)
NoLateAnswer == ~staleDropped
NoOutOfOrder == ~outOfOrder
NoStopWhileOpen == ~withdrewOpen
NoSessionApproval == ~session
NoClosedByResume == ~closedByResume
NoSwitchWhileOpen == ~switchedOpen
================================================================================

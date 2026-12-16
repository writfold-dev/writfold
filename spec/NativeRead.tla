----------------------------- MODULE NativeRead -----------------------------
EXTENDS Naturals

(***************************************************************************
#452: one read, one possible change to the validated bindings, one restart.
`starts` is an independent count at the adapter, not a journal entry. A
forced intent precedes dispatch. An interruption either side of dispatch can
leave the same durable prefix. There is no automatic retry. Cancellation is
a publication fence: a result may still arrive and be retained locally.

`live` abstracts the complete identity and guard recheck, not a grant
provided by the client. `reply` is the captured adapter result, which may
instead name an old attempt. `released` refers to releasing bytes for the
next request, not an inference or remote acknowledgement. All actions except
Start are local. The crash drops the volatile reply and freezes automatic
continuation. No fairness, OS containment or storage atomicity claim here.
***************************************************************************)
CONSTANT Fault
VARIABLE s

Init == s = [journal |-> "empty", live |-> TRUE, cancelled |-> FALSE,
             starts |-> 0, startedLive |-> FALSE, reply |-> "none",
             released |-> FALSE, recovered |-> FALSE, gap |-> FALSE,
             late |-> FALSE, startsAtCrash |-> 0]

Active == ~s.recovered /\ ~s.released
Authorized == s.live /\ ~s.cancelled

Request == /\ Active /\ s.journal = "empty" /\ Authorized
           /\ s' = [s EXCEPT !.journal = "pending"]

Revoke == /\ Active /\ s.live
          /\ s' = [s EXCEPT !.live = FALSE]

Cancel == /\ Active /\ ~s.cancelled
          /\ s' = [s EXCEPT !.cancelled = TRUE]

Start == /\ Active /\ s.journal = "pending" /\ s.starts = 0
         /\ Authorized \/ Fault = "SkipRecheck"
         /\ s' = [s EXCEPT !.starts = 1, !.startedLive = Authorized]

Witness == /\ Active /\ s.journal = "pending" /\ s.starts = 1
           /\ s' = [s EXCEPT !.journal = "started"]

Receive == /\ Active /\ s.journal = "started" /\ s.reply = "none"
           /\ \E r \in {"current", "other", "error"} :
                 s' = [s EXCEPT !.reply = r, !.late = s.cancelled]

Record == /\ Active /\ s.journal = "started" /\ s.reply # "none"
          /\ s' = [s EXCEPT !.journal = IF s.reply = "other" /\ Fault # "AcceptOther"
                                         THEN "conflict" ELSE "finished"]

Publish == /\ Active /\ s.live /\ (~s.cancelled \/ Fault = "LatePublish")
           /\ s.journal = "finished" \/ (Fault = "BeforeCommit" /\ s.journal = "started")
           /\ s.reply # "error" /\ s.reply # "none"
           /\ s' = [s EXCEPT !.released = TRUE]

\* A torn append, lost result or lost acknowledgement leaves no new evidence.
Crash == /\ Active
         /\ s' = [s EXCEPT !.recovered = TRUE, !.reply = "none",
                   !.gap = s.journal \in {"pending", "started", "conflict"}
                           /\ Fault # "DropGap",
                   !.startsAtCrash = s.starts,
                   !.starts = IF Fault = "Replay" /\ s.journal = "pending"
                              THEN @ + 1 ELSE @]

Next == Request \/ Revoke \/ Cancel \/ Start \/ Witness \/ Receive \/ Record \/ Publish \/ Crash
Spec == Init /\ [][Next]_s

NoReplay == s.recovered => s.starts = s.startsAtCrash
AtMostOnce == s.starts <= 1
Authority == s.starts > 0 => s.startedLive
NoFalseNegative == (s.recovered /\ s.journal = "pending") => s.gap
NoLostResult == (s.recovered /\ s.journal \in {"started", "conflict"}) => s.gap
OnlyCommitted == s.released => s.journal = "finished"
OnlyMatching == s.released => s.reply = "current"
CancelFences == s.released => Authorized
ReplayIsInert == [][s.recovered' => s.starts' = s.starts]_s

\* Deliberately false invariants for reachability probes.
NoSuccess == ~s.released
NoLateResult == ~(s.late /\ s.journal = "finished" /\ s.reply = "current")
NoUncertainStart == ~(s.recovered /\ s.gap /\ s.starts = 1 /\ s.journal = "pending")
NoUnstartedIntent == ~(s.recovered /\ s.gap /\ s.starts = 0 /\ s.journal = "pending")
=============================================================================

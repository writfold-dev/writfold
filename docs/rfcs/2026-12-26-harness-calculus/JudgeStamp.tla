----------------------------- MODULE JudgeStamp -----------------------------
(* The judge reads the world, and the world moves between the moment a
   call is judged and the moment it starts: an answer is taken back, a
   mode is switched, a policy file changes, a sibling spends from a shared
   allowance. A draft beside docs/rfcs/2026-12-26-harness-calculus.md; in
   no gate.

   What the driver owes:
     - a verdict carries the identity of WHAT IT READ, not of everything
       any verdict could read. A sibling's line in the ledger that this
       verdict did not read (Noise) moves nothing here;
     - the performer starts only while what the verdict read is as it
       was. Otherwise the call is judged again, not refused;
     - a person's yes is for what they were shown: the call and the cells
       it names as they stood. It is void only when that moved. A rule
       that moved and still asks does not ask again;
     - judging again and starting are one step, under the judge's lock.
       The lock covers the statements the engine holds; it holds no file
       still. So a sibling that keeps moving something this verdict does
       read (Spend) cannot hold the call for ever: the property Starts.

   What is promised is soundness at the start. The probe Revoked shows
   that an operation which has started is not ended by a later no: ending
   it is `stop`, a call of its own. *)
EXTENDS Naturals

CONSTANTS Moves,   \* how often the rule or what was shown may change
          Mutant   \* "none", or the planted mistake

VARIABLES rule,       \* what the statements say of the call now: "hold" | "ask" | "no"
          ruleMoved,  \* what the verdict read of the statements moved since it was given
          shownMoved, \* what the person was (or would be) shown moved since
          yes,        \* the person said yes to what they were shown
          state,      \* "asked" | "box" | "passed" | "running" | "refused"
          okAtStart,  \* ghost: what the judge says in the state it started in
          prompts,    \* ghost: boxes opened
          shownMoves, \* ghost: how often what is shown moved
          moves

vars == <<rule, ruleMoved, shownMoved, yes, state, okAtStart, prompts, shownMoves, moves>>

Init == /\ rule \in {"hold", "ask", "no"} /\ ruleMoved = FALSE /\ shownMoved = FALSE
        /\ yes = FALSE /\ state = "asked" /\ okAtStart = TRUE
        /\ prompts = 0 /\ shownMoves = 0 /\ moves = 0

(* The judge's word in the present state. *)
Good == rule = "hold" \/ (rule = "ask" /\ yes /\ ~shownMoved)

(* The verdict on the present state, and where the call goes with it.
   `go` is where a pass leads: "passed" from the judge, "running" from a
   start that judged again. *)
Verdict(go) ==
    /\ ruleMoved' = FALSE
    /\ CASE rule = "no" ->
              state' = "refused" /\ UNCHANGED <<shownMoved, yes, prompts, okAtStart>>
         [] Good ->
              /\ state' = go /\ UNCHANGED <<shownMoved, yes, prompts>>
              /\ okAtStart' = IF go = "running" THEN TRUE ELSE okAtStart
         [] OTHER ->  \* it asks, and no yes stands for what would be shown
              /\ state' = "box" /\ prompts' = prompts + 1
              /\ shownMoved' = FALSE /\ yes' = FALSE /\ UNCHANGED okAtStart

Judge == /\ state = "asked" /\ Verdict("passed")
         /\ UNCHANGED <<rule, shownMoves, moves>>

(* The person answers the box. *)
Answer == /\ state = "box"
          /\ \/ yes' = TRUE /\ state' = "passed"
             \/ yes' = FALSE /\ state' = "refused"
          /\ UNCHANGED <<rule, ruleMoved, shownMoved, okAtStart, prompts, shownMoves, moves>>

(* A statement about this call changes. *)
MoveRule == /\ moves < Moves /\ state # "refused"
            /\ rule' \in {"hold", "ask", "no"}
            /\ ruleMoved' = (Mutant # "SilentMove" \/ ruleMoved)
            /\ moves' = moves + 1
            /\ UNCHANGED <<shownMoved, yes, state, okAtStart, prompts, shownMoves>>

(* What the person was shown changes: a cell the call names. *)
MoveShown == /\ moves < Moves /\ state \notin {"running", "refused"}
             /\ shownMoved' = TRUE /\ shownMoves' = shownMoves + 1
             /\ moves' = moves + 1
             /\ UNCHANGED <<rule, ruleMoved, yes, state, okAtStart, prompts>>

(* A sibling moves something this verdict read, without changing it: it
   spends from an allowance that still suffices. As often as it likes. *)
Spend == /\ state \notin {"running", "refused"} /\ ~ruleMoved
         /\ ruleMoved' = TRUE
         /\ UNCHANGED <<rule, shownMoved, yes, state, okAtStart, prompts, shownMoves, moves>>

(* A sibling writes a line this verdict did not read. Only under one
   stamp for everything does it matter. *)
Noise == /\ state \notin {"running", "refused"} /\ Mutant = "OneStamp" /\ ~ruleMoved
         /\ ruleMoved' = TRUE
         /\ UNCHANGED <<rule, shownMoved, yes, state, okAtStart, prompts, shownMoves, moves>>

(* The performer starts; or what the verdict read moved, and the call is
   judged again and started in the same step. *)
Start == /\ state = "passed"
         /\ CASE (~ruleMoved /\ ~shownMoved) \/ Mutant = "NoCompare" ->
                   /\ state' = "running" /\ okAtStart' = Good
                   /\ UNCHANGED <<ruleMoved, shownMoved, yes, prompts>>
              [] Mutant = "OneStamp" ->  \* the pass is thrown away whole, the yes with it
                   /\ state' = "asked" /\ yes' = FALSE
                   /\ UNCHANGED <<ruleMoved, shownMoved, okAtStart, prompts>>
              [] Mutant = "Requeue" ->   \* judged again in a step of its own
                   /\ state' = "asked"
                   /\ UNCHANGED <<ruleMoved, shownMoved, yes, okAtStart, prompts>>
              [] OTHER -> Verdict("running")
         /\ UNCHANGED <<rule, shownMoves, moves>>

Done == state \in {"running", "refused"} /\ UNCHANGED vars

Next == Judge \/ Answer \/ MoveRule \/ MoveShown \/ Spend \/ Noise \/ Start \/ Done

Spec == Init /\ [][Next]_vars /\ WF_vars(Judge) /\ WF_vars(Answer) /\ WF_vars(Start)

TypeOK == /\ rule \in {"hold", "ask", "no"}
          /\ ruleMoved \in BOOLEAN /\ shownMoved \in BOOLEAN /\ yes \in BOOLEAN
          /\ state \in {"asked", "box", "passed", "running", "refused"}
          /\ okAtStart \in BOOLEAN /\ prompts \in 0..(Moves + 1)
          /\ shownMoves \in 0..Moves /\ moves \in 0..Moves

(* An operation that started was passed by the judge in the state it
   started in. *)
StartedAsJudged == state = "running" => okAtStart

(* A person is asked again only when what they were shown moved. *)
NoSecondBox == prompts <= 1 + shownMoves

(* A call is started or refused in the end, whatever siblings do. *)
Starts == <>(state \in {"running", "refused"})

(* Not promised: that a running operation is still allowed. *)
NeverRevoked == state = "running" => rule # "no"
=============================================================================

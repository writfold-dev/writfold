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
       it names as they stood. It is void only when that moved, or when
       the person takes it back before the start (TakeBack): then the
       call is asked again. A rule that moved and still asks does not ask
       again;
     - judging again and starting are one step, under the judge's lock.
       The lock covers the statements the engine holds; it holds no file
       still. So a sibling that keeps moving something this verdict does
       read (Spend) cannot hold the call for ever: the property Starts.

   What is promised is soundness at the start. The probe Revoked shows
   that an operation which has started is not ended by a later no: ending
   it is `stop`, a call of its own.

   What is assumed for Starts: what the person is shown moves, and a yes
   is taken back, finitely often. The probe Restless drops the first: a
   sibling that keeps writing a cell the call names has the person asked
   again each time, and the call never starts. That is not promised, and
   it cannot be: the other choice starts on a yes for something else.

   What the one step of Start stands for: the lock holds the engine's own
   statements. A file or a record the verdict read is compared in that
   step and can move after the compare and before the performer's first
   act; that is a move after the start, as far as this model and the
   promise go. *)
EXTENDS Naturals

CONSTANTS Moves,   \* how often the rule or what was shown may change
          Mutant   \* "none", or the planted mistake

VARIABLES rule,       \* what the statements say of the call now: "hold" | "ask" | "no"
          ruleMoved,  \* what the verdict read of the statements moved since it was given
          shownMoved, \* what the person was (or would be) shown moved since
          yes,        \* the person said yes to what they were shown
          yesMoved,   \* a yes that the verdict read was taken back since
          state,      \* "asked" | "box" | "passed" | "running" | "refused"
          okAtStart,  \* ghost: what the judge says in the state it started in
          prompts,    \* ghost: boxes opened
          shownMoves, \* ghost: how often what is shown moved
          backs,      \* ghost: how often a yes was taken back
          moves

vars == <<rule, ruleMoved, shownMoved, yes, yesMoved, state, okAtStart, prompts, shownMoves, backs, moves>>

Init == /\ rule \in {"hold", "ask", "no"} /\ ruleMoved = FALSE /\ shownMoved = FALSE
        /\ yes = FALSE /\ yesMoved = FALSE /\ state = "asked" /\ okAtStart = TRUE
        /\ prompts = 0 /\ shownMoves = 0 /\ backs = 0 /\ moves = 0

(* The judge's word in the present state. *)
Good == rule = "hold" \/ (rule = "ask" /\ yes /\ ~shownMoved)

(* The verdict on the present state, and where the call goes with it.
   `go` is where a pass leads: "passed" from the judge, "running" from a
   start that judged again. *)
Verdict(go) ==
    /\ ruleMoved' = FALSE /\ yesMoved' = FALSE
    /\ CASE rule = "no" ->
              state' = "refused" /\ UNCHANGED <<shownMoved, yes, prompts, okAtStart>>
         [] Good ->
              /\ state' = go /\ UNCHANGED <<shownMoved, yes, prompts>>
              /\ okAtStart' = IF go = "running" THEN TRUE ELSE okAtStart
         [] OTHER ->  \* it asks, and no yes stands for what would be shown
              /\ state' = "box"
              /\ prompts' = IF Mutant = "Restless" THEN prompts ELSE prompts + 1
              /\ shownMoved' = FALSE /\ yes' = FALSE /\ UNCHANGED okAtStart

Judge == /\ state = "asked" /\ Verdict("passed")
         /\ UNCHANGED <<rule, shownMoves, backs, moves>>

(* The person answers the box. *)
Answer == /\ state = "box"
          /\ \/ yes' = TRUE /\ state' = "passed"
             \/ yes' = FALSE /\ state' = "refused"
          /\ UNCHANGED <<rule, ruleMoved, shownMoved, yesMoved, okAtStart, prompts, shownMoves, backs, moves>>

(* The person takes the yes back before the call started. *)
TakeBack == /\ moves < Moves /\ state = "passed" /\ yes
            /\ yes' = FALSE /\ yesMoved' = TRUE
            /\ backs' = backs + 1 /\ moves' = moves + 1
            /\ UNCHANGED <<rule, ruleMoved, shownMoved, state, okAtStart, prompts, shownMoves>>

(* A statement about this call changes. *)
MoveRule == /\ moves < Moves /\ state # "refused"
            /\ rule' \in {"hold", "ask", "no"}
            /\ ruleMoved' = (Mutant # "SilentMove" \/ ruleMoved)
            /\ moves' = moves + 1
            /\ UNCHANGED <<shownMoved, yes, yesMoved, state, okAtStart, prompts, shownMoves, backs>>

(* What the person was shown changes: a cell the call names. *)
MoveShown == /\ state \notin {"running", "refused"}
             /\ shownMoved' = TRUE
             /\ \/ /\ moves < Moves /\ Mutant # "Restless"
                   /\ shownMoves' = shownMoves + 1 /\ moves' = moves + 1
                \/ /\ Mutant = "Restless" /\ ~shownMoved  \* as often as it likes
                   /\ UNCHANGED <<shownMoves, moves>>
             /\ UNCHANGED <<rule, ruleMoved, yes, yesMoved, state, okAtStart, prompts, backs>>

(* A sibling moves something this verdict read, without changing it: it
   spends from an allowance that still suffices. As often as it likes. *)
Spend == /\ state \notin {"running", "refused"} /\ ~ruleMoved
         /\ ruleMoved' = TRUE
         /\ UNCHANGED <<rule, shownMoved, yes, yesMoved, state, okAtStart, prompts, shownMoves, backs, moves>>

(* A sibling writes a line this verdict did not read. Only under one
   stamp for everything does it matter. *)
Noise == /\ state \notin {"running", "refused"} /\ Mutant = "OneStamp" /\ ~ruleMoved
         /\ ruleMoved' = TRUE
         /\ UNCHANGED <<rule, shownMoved, yes, yesMoved, state, okAtStart, prompts, shownMoves, backs, moves>>

(* The performer starts; or what the verdict read moved, and the call is
   judged again and started in the same step. *)
Start == /\ state = "passed"
         /\ CASE (~ruleMoved /\ ~shownMoved /\ (~yesMoved \/ Mutant = "BackIgnored"))
                   \/ Mutant = "NoCompare" ->
                   /\ state' = "running" /\ okAtStart' = Good
                   /\ UNCHANGED <<ruleMoved, shownMoved, yes, yesMoved, prompts>>
              [] Mutant = "OneStamp" ->  \* the pass is thrown away whole, the yes with it
                   /\ state' = "asked" /\ yes' = FALSE
                   /\ UNCHANGED <<ruleMoved, shownMoved, yesMoved, okAtStart, prompts>>
              [] Mutant = "Requeue" ->   \* judged again in a step of its own
                   /\ state' = "asked"
                   /\ UNCHANGED <<ruleMoved, shownMoved, yes, yesMoved, okAtStart, prompts>>
              [] OTHER -> Verdict("running")
         /\ UNCHANGED <<rule, shownMoves, backs, moves>>

Done == state \in {"running", "refused"} /\ UNCHANGED vars

Next == Judge \/ Answer \/ TakeBack \/ MoveRule \/ MoveShown \/ Spend \/ Noise \/ Start \/ Done

Spec == Init /\ [][Next]_vars /\ WF_vars(Judge) /\ WF_vars(Answer) /\ WF_vars(Start)

TypeOK == /\ rule \in {"hold", "ask", "no"}
          /\ ruleMoved \in BOOLEAN /\ shownMoved \in BOOLEAN /\ yes \in BOOLEAN
          /\ yesMoved \in BOOLEAN /\ backs \in 0..Moves
          /\ state \in {"asked", "box", "passed", "running", "refused"}
          /\ okAtStart \in BOOLEAN /\ prompts \in 0..(Moves + 1)
          /\ shownMoves \in 0..Moves /\ moves \in 0..Moves

(* An operation that started was passed by the judge in the state it
   started in. *)
StartedAsJudged == state = "running" => okAtStart

(* A person is asked again only when what they were shown moved, or when
   they took their yes back. *)
NoSecondBox == prompts <= 1 + shownMoves + backs

(* A call is started or refused in the end, whatever siblings do. *)
Starts == <>(state \in {"running", "refused"})

(* Not promised: that a running operation is still allowed. *)
NeverRevoked == state = "running" => rule # "no"
=============================================================================

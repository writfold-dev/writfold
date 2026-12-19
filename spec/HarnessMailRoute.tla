------------------------- MODULE HarnessMailRoute -------------------------
(***************************************************************************)
(* Mail is routed by address, never by display name (#528; RFC             *)
(* docs/rfcs/2026-12-18-subagents-and-tools.md, "Mail"; kernel            *)
(* `native::mail::route`, `engine/agents.rs`).                             *)
(*                                                                         *)
(* `main` has two children with the same display name, `rev`. The host     *)
(* assigned them the addresses `main/rev` and `main/rev#2`. A message      *)
(* names an address; one live holder queues it in that agent's box, a     *)
(* finished holder bounces it to the sender, and an address nobody held    *)
(* is refused. A child's end bounces the mail still waiting for it.        *)
(* Mutant ByName: the host looks the recipient up by display name and      *)
(* takes the first live match.                                             *)
(***************************************************************************)
EXTENDS Naturals, Sequences, FiniteSets

CONSTANTS MaxMail, ByName

Kids == {"k1", "k2"}
Addrs == {"main/rev", "main/rev#2", "main/gone"}
Owner == [k \in Kids |-> IF k = "k1" THEN "main/rev" ELSE "main/rev#2"]
NameOf == [k \in Kids |-> "rev"]
Msgs == 1..MaxMail

VARIABLES alive, ended, box, mstate, maddr, mto, nextMsg
vars == <<alive, ended, box, mstate, maddr, mto, nextMsg>>

Init ==
  /\ alive = [k \in Kids |-> TRUE]
  /\ ended = [k \in Kids |-> FALSE]
  /\ box = [k \in Kids |-> <<>>]
  /\ mstate = [m \in Msgs |-> "unsent"]
  /\ maddr = [m \in Msgs |-> "main/gone"]
  /\ mto = [m \in Msgs |-> "none"]
  /\ nextMsg = 0

LiveHolders(a) == {k \in Kids : alive[k] /\ Owner[k] = a}
EndedHolders(a) == {k \in Kids : ended[k] /\ Owner[k] = a}
ByNameHolders == {k \in Kids : alive[k] /\ NameOf[k] = "rev"}

(* The operator or `main` mails address `a`. *)
Send(a) ==
  LET m == nextMsg + 1 IN
  /\ nextMsg < MaxMail
  /\ nextMsg' = m /\ maddr' = [maddr EXCEPT ![m] = a]
  /\ IF ByName /\ a # "main/gone"
       THEN IF ByNameHolders = {}
              THEN /\ mstate' = [mstate EXCEPT ![m] = "bounced"] /\ UNCHANGED <<box, mto>>
              ELSE LET k == IF "k1" \in ByNameHolders THEN "k1" ELSE "k2" IN
                   /\ box' = [box EXCEPT ![k] = Append(@, m)]
                   /\ mto' = [mto EXCEPT ![m] = k]
                   /\ mstate' = [mstate EXCEPT ![m] = "waiting"]
       ELSE IF Cardinality(LiveHolders(a)) = 1
              THEN LET k == CHOOSE x \in LiveHolders(a) : TRUE IN
                   /\ box' = [box EXCEPT ![k] = Append(@, m)]
                   /\ mto' = [mto EXCEPT ![m] = k]
                   /\ mstate' = [mstate EXCEPT ![m] = "waiting"]
              ELSE /\ UNCHANGED <<box, mto>>
                   /\ mstate' = [mstate EXCEPT ![m] =
                        IF EndedHolders(a) # {} THEN "bounced" ELSE "refused"]
  /\ UNCHANGED <<alive, ended>>

(* `k`'s next request is assembled: the head of its box is delivered. *)
Deliver(k) ==
  /\ alive[k] /\ box[k] # <<>>
  /\ mstate' = [mstate EXCEPT ![Head(box[k])] = "delivered"]
  /\ box' = [box EXCEPT ![k] = Tail(@)]
  /\ UNCHANGED <<alive, ended, maddr, mto, nextMsg>>

(* `k`'s turn ends: mail still waiting for it bounces to its senders. *)
End(k) ==
  /\ alive[k]
  /\ alive' = [alive EXCEPT ![k] = FALSE] /\ ended' = [ended EXCEPT ![k] = TRUE]
  /\ mstate' = [m \in Msgs |-> IF m \in {box[k][i] : i \in 1..Len(box[k])} THEN "bounced" ELSE mstate[m]]
  /\ box' = [box EXCEPT ![k] = <<>>]
  /\ UNCHANGED <<maddr, mto, nextMsg>>

Next == \/ \E a \in Addrs : Send(a)
        \/ \E k \in Kids : Deliver(k) \/ End(k)

Spec == Init /\ [][Next]_vars

TypeOK ==
  /\ mstate \in [Msgs -> {"unsent", "waiting", "delivered", "bounced", "refused"}]
  /\ box \in [Kids -> Seq(Msgs)]

(* Mail reaches the agent its address names, never another that shares   *)
(* its display name.                                                      *)
RightBox == \A m \in Msgs :
  mstate[m] \in {"waiting", "delivered"} => Owner[mto[m]] = maddr[m]

(* A finished agent's box is empty: nothing is queued for an ended agent  *)
(* and nothing is kept past its end.                                      *)
NothingForTheEnded == \A k \in Kids : ~alive[k] => box[k] = <<>>

=============================================================================

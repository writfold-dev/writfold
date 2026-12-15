---------------------------- MODULE ExitBinding ----------------------------
EXTENDS Naturals, Sequences, FiniteSets

(***************************************************************************
Prospective recorded exits (#429; docs/rfcs/2026-12-14-recorded-exits.md).
Loop checks placement and the bound; RunGraph checks the fold and snapshot
ordering. Here one loop has its static first body and may start bodies 2
and 3. These are body ranks, not splice ordinals. Another gate is owed, so
neither a good nor a missing witness should prevent either start.

Two *independent* create-new writes: a command receipt with an optional
repository key, and an again splice with an optional witness inside the
event digest. As in KbWrite, the link of a complete synced file is visible
before directory sync. One writer holds the lock from link through sync.
A power loss can discard the link and any in-flight judgment. A surviving
whole file is covered by sync then crash. Earlier kill points (temporary,
retained files or policy pin/snapshots only) leave the target name absent
and are stuttering here. No repair write or extra log. One again session
can judge outside the lock, even while a receipt is being published.

One run, loop, gate and declaration. Two canonical paths. A and B stand for
distinct verified receipt digests with the same repository key and checked
outcome. Old lacks a key. A lost retained file leaves A's digest readable
but unusable. Other writers may remove or replace a filing between reads,
even restoring the old bytes. They do not rewrite splices. Each replay is
on one immutable tree of the durable files, not a mix of reads or a lookup
of today's winner. Trust history and collision resistance, not the path.

Assume valid history, exact path, typed judgment and repository resolution
as inputs. checked abstracts current mechanical eligibility (false also
covers a legacy writer); repo is derived independently at judgment. Fixed
run/gate, scope, definition and premise order factor out of the witness.
Not checking their extraction, ranking, Git, parsing, hashing, comparison
or the Rust. Safety only. The .cfg files name the single-fault controls.
***************************************************************************)
CONSTANTS None, Mutant
Paths == {"p", "q"}
Keyed == {"A", "B"}
Receipts == Keyed \cup {"Old"}
Digest(r) == IF r = "lost" THEN "A" ELSE r
Key(r) == IF Digest(r) \in Keyed THEN "repo" ELSE None
Event(p, pin) == [path |-> p, pin |-> pin]

VARIABLES files, splices, link, pending, crash,
          judged  \* ghost: expected source at judgment; never read by replay or guards
vars == <<files, splices, link, pending, crash, judged>>
Init ==
  /\ files = [p \in Paths |-> None]
  /\ splices = <<>> /\ judged = <<>>
  /\ link = None /\ pending = None /\ crash = None

LinkReceipt(p, r) ==
  /\ link = None /\ files[p] = None
  /\ link' = [kind |-> "receipt", path |-> p, bytes |-> r]
  /\ UNCHANGED <<files, splices, pending, crash, judged>>

Visible(p) == IF link /= None /\ link.kind = "receipt" /\ link.path = p
              THEN link.bytes ELSE files[p]

\* Carry the selected read across the gap before publication. No evidence
\* and a path without a witness are both legal, including on a retry.
Judge(p, repo, checked) ==
  LET r == IF p = None THEN None ELSE Visible(p)
      expected == IF checked /\ repo = "repo" /\ r \in Keyed THEN r ELSE None
  IN
  /\ pending = None /\ Len(splices) < 2
  /\ link /= None => link.kind = "receipt"
  /\ p /= None => r \in Receipts
  /\ pending' = [path |-> p, seen |-> r, repo |-> repo, checked |-> checked,
                 expected |-> Event(p, expected)]
  /\ UNCHANGED <<files, splices, link, crash, judged>>

Capture(j) ==
  LET r == IF Mutant = "SecondRead" /\ j.path /= None /\ files[j.path] \in Keyed
           THEN files[j.path] ELSE j.seen
  IN IF j.checked /\ r \in Receipts /\ Key(r) /= None
        /\ (Mutant = "IgnoreRepo" \/ Key(r) = j.repo)
     THEN Digest(r) ELSE None

\* The placement guard still stands. It does not re-judge the receipt.
LinkSplice ==
  /\ link = None /\ pending /= None
  /\ Mutant = "RequireWitness" => Capture(pending) /= None
  /\ link' = [kind |-> "splice", event |-> Event(pending.path, Capture(pending)),
              expected |-> pending.expected]
  /\ pending' = None
  /\ UNCHANGED <<files, splices, crash, judged>>

AppendSplice(e) ==
  /\ splices' = Append(splices, e)
  /\ judged' = Append(judged, link.expected)

Sync ==
  /\ link /= None
  /\ IF link.kind = "receipt"
       THEN /\ files' = [files EXCEPT ![link.path] = link.bytes]
            /\ UNCHANGED <<splices, judged>>
       ELSE AppendSplice(link.event) /\ UNCHANGED files
  /\ link' = None /\ UNCHANGED <<pending, crash>>

Crash ==
  /\ crash = None
  /\ LET interrupted == link /= None /\ link.kind = "splice" IN
       /\ crash' = IF interrupted /\ Len(splices) = 1 /\ link.event.pin /= None
                   THEN "retry" ELSE "other"
       \* Mutant: the splice became durable before its optional witness.
       /\ IF interrupted /\ Mutant = "SplitWitness"
            THEN AppendSplice(Event(link.event.path, None))
            ELSE UNCHANGED <<splices, judged>>
  /\ link' = None /\ pending' = None /\ UNCHANGED files

Outside(p) ==
  /\ files[p] /= None
  /\ \E r \in (Keyed \cup {None, "lost"}) \ {files[p]} :
       /\ r = "lost" => files[p] = "A"
       /\ files' = [files EXCEPT ![p] = r]
  /\ UNCHANGED <<splices, link, pending, crash, judged>>

Next ==
  \/ \E p \in Paths, r \in Receipts : LinkReceipt(p, r)
  \/ \E p \in Paths \cup {None}, k \in {"repo", "other"}, c \in BOOLEAN : Judge(p, k, c)
  \/ LinkSplice \/ Sync \/ Crash
  \/ \E p \in Paths : Outside(p)
Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
\* Reopen from the files alone. Collect pins BEFORE filtering to the one
\* filing that still reads. A legacy citation makes no claim about bytes.
Pins(p) == {splices[i].pin : i \in {j \in DOMAIN splices : splices[j].path = p}} \ {None}

Replay(e) ==
  LET p == IF Mutant = "Fallback" /\ e.path /= None /\ files[e.path] = None
           THEN CHOOSE q \in Paths : q /= e.path ELSE e.path
      r == IF p = None THEN None ELSE files[p]
  IN IF (Mutant = "IgnoreRetained" \/ r \in Receipts) /\ Key(r) /= None
        /\ (Mutant = "IgnoreConflict" \/ Cardinality(Pins(e.path)) <= 1)
        /\ IF e.pin = None THEN Mutant = "Backfill"
           ELSE Mutant = "PathOnly" \/ e.pin = Digest(r)
     THEN Event(p, Digest(r)) ELSE None

\* Restart preserves exactly the synced files and discards both in-flight reads and links.
CrashCut == [][crash' /= crash =>
                (UNCHANGED <<files, splices>> /\ pending' = None /\ link' = None)]_vars

\* A whole witnessed splice or no splice, never a different or partial read.
SameRead == splices = judged

\* Optional means optional even when the selected receipt disappeared.
CanPublish == (pending /= None /\ link = None) => ENABLED LinkSplice

\* The replayed source must be the one judged, including after a crash.
NoSubstitution ==
  \A i \in DOMAIN splices : Replay(splices[i]) /= None => Replay(splices[i]) = judged[i]

IntactSource ==
  \A i \in DOMAIN splices : LET a == Replay(splices[i]) IN a /= None => files[a.path] = a.pin

\* Even a still-readable side of a disagreement is withheld.
ConflictsWithholdBoth ==
  \A i, j \in DOMAIN splices :
    LET a == splices[i] b == splices[j] IN
    (a.path = b.path /\ a.pin /= None /\ b.pin /= None /\ a.pin /= b.pin)
      => Replay(a) = None /\ Replay(b) = None

\* Conversely a uniquely pinned source survives, including repeated use.
RecoverIntact ==
  \A i \in DOMAIN judged :
    LET a == judged[i] IN
    (a.pin /= None /\ files[a.path] = a.pin /\
      \A j \in DOMAIN judged : judged[j].path = a.path => judged[j].pin \in {None, a.pin})
      => Replay(splices[i]) = a

\* Probe: a crash interrupted the second append, then the retry cited the
\* first filing again and both citations can be resolved.
NoReuseAfterCrash ==
  ~(crash = "retry" /\ Len(splices) = 2 /\ Replay(splices[1]) /= None
    /\ Replay(splices[1]) = Replay(splices[2]))
=============================================================================

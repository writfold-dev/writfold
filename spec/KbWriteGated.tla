---------------------------- MODULE KbWriteGated ----------------------------
EXTENDS Naturals, FiniteSets

(***************************************************************************
A gated `status ID --set WORD` (#285, #322): a lifecycle edge with `[needs]`
(crates/writfold-kb/src/write/lifecycle.rs `plan`/`settle`, gated.rs `judge`,
gate/record.rs `about`/`judge`, write/atomic.rs `Op::Replace`). It extends
the write protocol of spec/KbWrite.tla (replace against the expected bytes,
re-checked under the lock, publish by rename, directory sync; a crash at any
moment reverts to the durable state) with the judging that precedes it. It
is a module of its own, as RunKey is, so that KbWrite's 18 million states
are not multiplied.

The record is one file. Its bytes are identified by a digest, here a number:
an edit may give the record any digest of a small set, so A -> B -> A
(a revert) is in the model. It
holds a state word (`old`, `new`) and, once taken across the gated edge,
`writfold_change` (chg): the digest it was taken from and the receipts it
stood on.

Receipts. A gate run files a receipt about the record's bytes at that
moment (a gate and the digest it was bound to, `bound_record`). Receipts
are files of their own; a gate may be run for older bytes (a digest that has
since been replaced), and a receipt is never removed.

A setter does, in the code's order:
  Read     lifecycle.rs `unmanaged_text`: the record's bytes (rd), whose
           digest becomes the `expected` of the Replace; the new bytes are
           computed from them.
  Judge    gated.rs `judge` over the bytes of that read (#324,
           `record::of_bytes`; no second read): for each needed gate, the
           newest receipt bound to rd's digest. (SecondRead models the code
           before #324: `record::about` read the file AGAIN, jd.) All met: the receipts' paths are kept; else
           a refusal that writes nothing.
  Lock     `atomic::apply` takes the per-KB lock.
  Check    `Op::Replace`: the file's digest now must equal `expected`
           (else a conflict, exit 3).
  Publish  rename, then sync the directory, then unlock.
A power loss at any moment: the visible file reverts to the durable one,
every setter dies and the lock is released. Receipts are durable when filed.

An editor changes the record's other fields (a new digest, same state word
and same writfold_change). By default it is another Writfold write, which
takes the lock; with OutsideEditor it is another tool, which does not.

Gate premises (#326, docs/rfcs/2026-12-02-premise-pins.md, "Gate premises:
implementation amendment"). A second record, the premise (prem), that a gate
declares; other writers edit it to any digest of the small set, so A -> B -> A
is in the model. A receipt is filed by a gate run (gate/run.rs `command`):
  Capture   the subject's digest (any, older bytes too) and the premise's
            revision now (`premises::capture`; an unresolved premise refuses
            the run and writes nothing, not modelled);
  Read      the checker may read the premise, at any moment of its run, or
            never: what it read is a ghost, never seen by Writfold;
  Recheck   after the command exits the premise is read again; another
            revision makes the outcome unknown (`subject_moved`);
  File      one create-new receipt that records the captured revision.
A power loss during a run kills it: no receipt. At most MaxReceipts are
filed (a bound for the state space). Judging counts a receipt for a
gate only while it passed, is bound to the judged digest, and its recorded
premise revision is the present one (`pin::revision` through
`gate::premise::evidence`).

Mutants (constants): Recheck (the digest check under the lock),
SecondRead (judge by a second read of the file, the code before #324),
BindDigest (a receipt meets a gate only when bound
to the judged digest), PremiseRecheck (the premise read again after the
command exits), PremisePin (judging counts a receipt only while its premise
revision is the present one).

Properties: GatedBound (a gated edge is taken only on receipts bound to the
digest the new bytes were computed from, one per needed gate), ReplacedIsBase
(what the write replaced is what it was computed from and judged against),
NeverHalf (the record, visible and durable, is the old state, or the new
state with its change), ReceiptsCurrent (the receipts in writfold_change
exist, passed and are bound to the digest it names), GatedPremiseHeld (a
gated edge is taken only on receipts whose recorded premise revision was the
present one when it was judged), ObservedInput (a passing receipt whose
checker read another premise revision than the one recorded saw the premise
edited and reverted during its run: the receipt's claim is the observed-input
one). NoLostEdit and CheckerReadRecorded are probes: both must be violated
(reachable); the second shows that a recorded revision is not proof of what
the checker read.

Not modelled: a receipt's definition and scope digests (a stale receipt here
is one about other bytes of the record), more than one premise, a premise
that does not resolve, the premise read again under the setter's lock (it is
judged when the setter judges, as the receipts are), Git.
***************************************************************************)
CONSTANTS MaxSeq, MaxCrashes, Recheck, SecondRead, BindDigest, OutsideEditor
CONSTANTS MaxPEdits, MaxReceipts, PremiseRecheck, PremisePin
CONSTANTS None

Contents == 0..2
Gates == {"g1", "g2"}
Revisions == 0..1   \* the premise's: two are enough for A -> B -> A
Setters == {"s1", "s2"}
Digests == Nat

VARIABLES
  file, dfile,        \* the record: visible and durable
  seq,                \* edits made
  receipts,           \* filed receipts (Receipt below)
  lock,
  pc, rd, jd, plan,   \* each setter: place, first read, judging read, its write
  jp,                 \* each setter: the premise revision when it judged (ghost)
  crashes,
  taken,              \* writes made across the gated edge
  prem, pedits,       \* the premise record's revision, and edits made to it
  run                 \* the gate run in progress, or None

vars == <<file, dfile, seq, receipts, lock, pc, rd, jd, plan, jp, crashes, taken,
          prem, pedits, run>>

\* A receipt: the gate, the record digest it is bound to, the premise
\* revision it records, its outcome; `read` (what the checker read) and
\* `edits` (premise edits during the run) are ghosts for the properties.
Receipt(g, d, p, out, read, edits) ==
  [g |-> g, d |-> d, p |-> p, out |-> out, read |-> read, edits |-> edits]

Rec(id, st, chg) == [id |-> id, st |-> st, chg |-> chg]

Init ==
  /\ file = Rec(0, "old", None) /\ dfile = file
  /\ seq = 0 /\ receipts = {} /\ lock = None
  /\ pc = [s \in Setters |-> "idle"]
  /\ rd = [s \in Setters |-> None] /\ jd = [s \in Setters |-> None]
  /\ plan = [s \in Setters |-> None]
  /\ jp = [s \in Setters |-> None]
  /\ crashes = 0 /\ taken = {}
  /\ prem = 0 /\ pedits = 0 /\ run = None

\* A gate run captures the subject's digest (the bytes now, or older ones)
\* and the premise's revision now.
Capture ==
  /\ run = None /\ Cardinality(receipts) < MaxReceipts
  /\ \E g \in Gates, d \in Contents :
       run' = [g |-> g, d |-> d, cap |-> prem, read |-> None, start |-> pedits,
               pc |-> "captured", out |-> None]
  /\ UNCHANGED <<file, dfile, seq, receipts, lock, pc, rd, jd, plan, jp, crashes, taken,
                 prem, pedits>>

\* The checker reads the premise at some moment of its run (or never).
CheckerRead ==
  /\ run /= None /\ run.pc = "captured" /\ run.read = None
  /\ run' = [run EXCEPT !.read = prem]
  /\ UNCHANGED <<file, dfile, seq, receipts, lock, pc, rd, jd, plan, jp, crashes, taken,
                 prem, pedits>>

\* After the command exits, the premise is read again.
RecheckPremise ==
  /\ run /= None /\ run.pc = "captured"
  /\ run' = [run EXCEPT !.pc = "checked",
                         !.out = IF ~PremiseRecheck \/ prem = run.cap THEN "pass" ELSE "unknown"]
  /\ UNCHANGED <<file, dfile, seq, receipts, lock, pc, rd, jd, plan, jp, crashes, taken,
                 prem, pedits>>

\* One create-new receipt, durable when filed, recording the captured revision.
FileReceipt ==
  /\ run /= None /\ run.pc = "checked"
  /\ receipts' = receipts \cup
       {Receipt(run.g, run.d, run.cap, run.out, run.read, pedits - run.start)}
  /\ run' = None
  /\ UNCHANGED <<file, dfile, seq, lock, pc, rd, jd, plan, jp, crashes, taken, prem, pedits>>

\* Another writer changes the premise record (to any revision: A -> B -> A).
EditPremise ==
  /\ pedits < MaxPEdits
  /\ \E c \in Revisions \ {prem} : prem' = c
  /\ pedits' = pedits + 1
  /\ UNCHANGED <<file, dfile, seq, receipts, lock, pc, rd, jd, plan, jp, crashes, taken, run>>

\* Another writer changes the record's other fields.
Edit ==
  /\ seq < MaxSeq
  /\ OutsideEditor \/ lock = None
  /\ \E c \in Contents \ {file.id} :
       file' = Rec(c, file.st, file.chg) /\ dfile' = file'
  /\ seq' = seq + 1
  /\ UNCHANGED <<receipts, lock, pc, rd, jd, plan, jp, crashes, taken, prem, pedits, run>>

Read(s) ==
  /\ pc[s] = "idle" /\ file.st = "old"
  /\ rd' = [rd EXCEPT ![s] = file]
  /\ pc' = [pc EXCEPT ![s] = "read"]
  /\ UNCHANGED <<file, dfile, seq, receipts, lock, jd, plan, jp, crashes, taken, prem, pedits, run>>

\* The second read and the judging. Unmet: nothing is written.
Judge(s) ==
  /\ pc[s] = "read"
  /\ LET d == IF SecondRead THEN file.id ELSE rd[s].id
         passed(g) == {r \in receipts : r.g = g /\ r.out = "pass"
                                         /\ (~PremisePin \/ r.p = prem)}
         bound(g) == IF BindDigest THEN {r \in passed(g) : r.d = d}
                                   ELSE passed(g)
         met == \A g \in Gates : bound(g) /= {}
         used == {CHOOSE r \in bound(g) : TRUE : g \in Gates}
     IN /\ jd' = [jd EXCEPT ![s] = d]
        /\ jp' = [jp EXCEPT ![s] = prem]
        /\ IF met
             THEN /\ plan' = [plan EXCEPT ![s] =
                      [expected |-> rd[s].id,
                       new |-> Rec(10 + rd[s].id, "new", [from |-> rd[s].id, rc |-> used])]]
                  /\ pc' = [pc EXCEPT ![s] = "judged"]
             ELSE /\ plan' = plan
                  /\ pc' = [pc EXCEPT ![s] = "idle"]
  /\ UNCHANGED <<file, dfile, seq, receipts, lock, rd, crashes, taken, prem, pedits, run>>

TakeLock(s) ==
  /\ pc[s] = "judged" /\ lock = None
  /\ lock' = s /\ pc' = [pc EXCEPT ![s] = "locked"]
  /\ UNCHANGED <<file, dfile, seq, receipts, rd, jd, plan, jp, crashes, taken, prem, pedits, run>>

Check(s) ==
  /\ pc[s] = "locked"
  /\ IF ~Recheck \/ file.id = plan[s].expected
       THEN pc' = [pc EXCEPT ![s] = "checked"] /\ UNCHANGED lock
       ELSE pc' = [pc EXCEPT ![s] = "idle"] /\ lock' = None
  /\ UNCHANGED <<file, dfile, seq, receipts, rd, jd, plan, jp, crashes, taken, prem, pedits, run>>

Publish(s) ==
  /\ pc[s] = "checked"
  /\ file' = plan[s].new
  /\ taken' = taken \cup {[from |-> rd[s].id, replaced |-> file.id,
                           judged |-> jd[s], rc |-> plan[s].new.chg.rc, prem |-> jp[s]]}
  /\ pc' = [pc EXCEPT ![s] = "published"]
  /\ UNCHANGED <<dfile, seq, receipts, lock, rd, jd, plan, jp, crashes, prem, pedits, run>>

SyncDir(s) ==
  /\ pc[s] = "published"
  /\ dfile' = file /\ pc' = [pc EXCEPT ![s] = "done"]
  /\ UNCHANGED <<file, seq, receipts, lock, rd, jd, plan, jp, crashes, taken, prem, pedits, run>>

Unlock(s) ==
  /\ pc[s] = "done"
  /\ lock' = None /\ pc' = [pc EXCEPT ![s] = "idle"]
  /\ UNCHANGED <<file, dfile, seq, receipts, rd, jd, plan, jp, crashes, taken, prem, pedits, run>>

Crash ==
  /\ crashes < MaxCrashes
  /\ crashes' = crashes + 1
  /\ file' = dfile /\ lock' = None
  /\ pc' = [s \in Setters |-> "idle"]
  /\ run' = None
  /\ UNCHANGED <<dfile, seq, receipts, rd, jd, plan, jp, taken, prem, pedits>>

Next ==
  \/ Capture \/ CheckerRead \/ RecheckPremise \/ FileReceipt \/ EditPremise
  \/ Edit \/ Crash
  \/ \E s \in Setters : Read(s) \/ Judge(s) \/ TakeLock(s) \/ Check(s)
                        \/ Publish(s) \/ SyncDir(s) \/ Unlock(s)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
\* Every needed gate has, among the receipts the change lists, one bound to
\* the digest the new bytes were computed from.
BoundTo(rc, d) == \A g \in Gates : \E r \in rc : r.g = g /\ r.d = d

GatedBound == \A t \in taken : BoundTo(t.rc, t.from)

\* The bytes replaced are the bytes the write was computed from and judged.
ReplacedIsBase == \A t \in taken : t.replaced = t.from /\ t.judged = t.from

WellFormed(r) ==
  \/ r.st = "old" /\ r.chg = None
  \/ r.st = "new" /\ r.chg /= None

NeverHalf == WellFormed(file) /\ WellFormed(dfile)

ReceiptsCurrent ==
  \A r \in {file, dfile} :
    r.st = "new" => /\ r.chg.rc \subseteq receipts
                    /\ BoundTo(r.chg.rc, r.chg.from)
                    /\ \A x \in r.chg.rc : x.d = r.chg.from /\ x.out = "pass"

TypeOK ==
  /\ file.id \in Digests /\ dfile.id \in Digests
  /\ lock \in Setters \cup {None}
  /\ crashes \in 0..MaxCrashes

\* A gated edge stood only on receipts whose recorded premise revision was
\* the present one when the setter judged (#326).
GatedPremiseHeld == \A t \in taken : \A r \in t.rc : r.p = t.prem

\* The observed-input claim (#326): a passing receipt whose checker read
\* another premise revision than the recorded one saw the premise edited and
\* reverted during its run; a single edit makes the outcome unknown.
ObservedInput ==
  \A r \in receipts :
    (r.out = "pass" /\ r.read /= None /\ r.read /= r.p) => r.edits >= 2

\* An edit made by another tool is not lost to a gated write (the probe).
NoLostEdit == \A t \in taken : t.replaced = t.from

\* Probe: a recorded premise revision is what the checker read. Must be
\* violated: an edit reverted during the run is not seen (the weaker,
\* observed-input claim is ObservedInput).
CheckerReadRecorded ==
  \A r \in receipts : (r.out = "pass" /\ r.read /= None) => r.read = r.p

Safety == GatedBound /\ ReplacedIsBase /\ NeverHalf /\ ReceiptsCurrent
          /\ GatedPremiseHeld /\ ObservedInput
=============================================================================

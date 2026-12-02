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

Mutants (constants): Recheck (the digest check under the lock),
SecondRead (judge by a second read of the file, the code before #324),
BindDigest (a receipt meets a gate only when bound
to the judged digest).

Properties: GatedBound (a gated edge is taken only on receipts bound to the
digest the new bytes were computed from, one per needed gate), ReplacedIsBase
(what the write replaced is what it was computed from and judged against),
NeverHalf (the record, visible and durable, is the old state, or the new
state with its change), ReceiptsCurrent (the receipts in writfold_change
exist and are bound to the digest it names). NoLostEdit is the probe's.

Not modelled: a receipt's definition and scope digests (a stale receipt here
is one about other bytes of the record), a user reverting the record to
earlier bytes (ABA), more than one record, Git.
***************************************************************************)
CONSTANTS MaxSeq, MaxCrashes, Recheck, SecondRead, BindDigest, OutsideEditor
CONSTANTS None

Contents == 0..2
Gates == {"g1", "g2"}
Setters == {"s1", "s2"}
Digests == Nat

VARIABLES
  file, dfile,        \* the record: visible and durable
  seq,                \* edits made
  receipts,           \* filed receipts: <<gate, digest>>
  lock,
  pc, rd, jd, plan,   \* each setter: place, first read, judging read, its write
  crashes,
  taken               \* writes made across the gated edge

vars == <<file, dfile, seq, receipts, lock, pc, rd, jd, plan, crashes, taken>>

Rec(id, st, chg) == [id |-> id, st |-> st, chg |-> chg]

Init ==
  /\ file = Rec(0, "old", None) /\ dfile = file
  /\ seq = 0 /\ receipts = {} /\ lock = None
  /\ pc = [s \in Setters |-> "idle"]
  /\ rd = [s \in Setters |-> None] /\ jd = [s \in Setters |-> None]
  /\ plan = [s \in Setters |-> None]
  /\ crashes = 0 /\ taken = {}

\* A gate run files a receipt about the bytes now, or about older ones.
FileReceipt ==
  \E g \in Gates, d \in Contents :
    /\ <<g, d>> \notin receipts
    /\ receipts' = receipts \cup {<<g, d>>}
    /\ UNCHANGED <<file, dfile, seq, lock, pc, rd, jd, plan, crashes, taken>>

\* Another writer changes the record's other fields.
Edit ==
  /\ seq < MaxSeq
  /\ OutsideEditor \/ lock = None
  /\ \E c \in Contents \ {file.id} :
       file' = Rec(c, file.st, file.chg) /\ dfile' = file'
  /\ seq' = seq + 1
  /\ UNCHANGED <<receipts, lock, pc, rd, jd, plan, crashes, taken>>

Read(s) ==
  /\ pc[s] = "idle" /\ file.st = "old"
  /\ rd' = [rd EXCEPT ![s] = file]
  /\ pc' = [pc EXCEPT ![s] = "read"]
  /\ UNCHANGED <<file, dfile, seq, receipts, lock, jd, plan, crashes, taken>>

\* The second read and the judging. Unmet: nothing is written.
Judge(s) ==
  /\ pc[s] = "read"
  /\ LET d == IF SecondRead THEN file.id ELSE rd[s].id
         bound(g) == IF BindDigest THEN {r \in receipts : r[1] = g /\ r[2] = d}
                                   ELSE {r \in receipts : r[1] = g}
         met == \A g \in Gates : bound(g) /= {}
         used == {CHOOSE r \in bound(g) : TRUE : g \in Gates}
     IN /\ jd' = [jd EXCEPT ![s] = d]
        /\ IF met
             THEN /\ plan' = [plan EXCEPT ![s] =
                      [expected |-> rd[s].id,
                       new |-> Rec(10 + rd[s].id, "new", [from |-> rd[s].id, rc |-> used])]]
                  /\ pc' = [pc EXCEPT ![s] = "judged"]
             ELSE /\ plan' = plan
                  /\ pc' = [pc EXCEPT ![s] = "idle"]
  /\ UNCHANGED <<file, dfile, seq, receipts, lock, rd, crashes, taken>>

TakeLock(s) ==
  /\ pc[s] = "judged" /\ lock = None
  /\ lock' = s /\ pc' = [pc EXCEPT ![s] = "locked"]
  /\ UNCHANGED <<file, dfile, seq, receipts, rd, jd, plan, crashes, taken>>

Check(s) ==
  /\ pc[s] = "locked"
  /\ IF ~Recheck \/ file.id = plan[s].expected
       THEN pc' = [pc EXCEPT ![s] = "checked"] /\ UNCHANGED lock
       ELSE pc' = [pc EXCEPT ![s] = "idle"] /\ lock' = None
  /\ UNCHANGED <<file, dfile, seq, receipts, rd, jd, plan, crashes, taken>>

Publish(s) ==
  /\ pc[s] = "checked"
  /\ file' = plan[s].new
  /\ taken' = taken \cup {[from |-> rd[s].id, replaced |-> file.id,
                           judged |-> jd[s], rc |-> plan[s].new.chg.rc]}
  /\ pc' = [pc EXCEPT ![s] = "published"]
  /\ UNCHANGED <<dfile, seq, receipts, lock, rd, jd, plan, crashes>>

SyncDir(s) ==
  /\ pc[s] = "published"
  /\ dfile' = file /\ pc' = [pc EXCEPT ![s] = "done"]
  /\ UNCHANGED <<file, seq, receipts, lock, rd, jd, plan, crashes, taken>>

Unlock(s) ==
  /\ pc[s] = "done"
  /\ lock' = None /\ pc' = [pc EXCEPT ![s] = "idle"]
  /\ UNCHANGED <<file, dfile, seq, receipts, rd, jd, plan, crashes, taken>>

Crash ==
  /\ crashes < MaxCrashes
  /\ crashes' = crashes + 1
  /\ file' = dfile /\ lock' = None
  /\ pc' = [s \in Setters |-> "idle"]
  /\ UNCHANGED <<dfile, seq, receipts, rd, jd, plan, taken>>

Next ==
  \/ FileReceipt \/ Edit \/ Crash
  \/ \E s \in Setters : Read(s) \/ Judge(s) \/ TakeLock(s) \/ Check(s)
                        \/ Publish(s) \/ SyncDir(s) \/ Unlock(s)

Spec == Init /\ [][Next]_vars

-----------------------------------------------------------------------------
\* Every needed gate has, among the receipts the change lists, one bound to
\* the digest the new bytes were computed from.
BoundTo(rc, d) == \A g \in Gates : \E r \in rc : r[1] = g /\ r[2] = d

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
                    /\ \A x \in r.chg.rc : x[2] = r.chg.from

TypeOK ==
  /\ file.id \in Digests /\ dfile.id \in Digests
  /\ lock \in Setters \cup {None}
  /\ crashes \in 0..MaxCrashes

\* An edit made by another tool is not lost to a gated write (the probe).
NoLostEdit == \A t \in taken : t.replaced = t.from

Safety == GatedBound /\ ReplacedIsBase /\ NeverHalf /\ ReceiptsCurrent
=============================================================================

---------------------------- MODULE NativePacket ----------------------------
EXTENDS Naturals, Sequences

(***************************************************************************
#452: the ordered two-read publication fence. NativeRead explores the
individual dispatch boundary. Here Enter abstracts an admitted start. The
observer's `first` records actual matching outcomes independently of `rows`.
Both calls may return the same bytes; their identities must still differ.
A repeated receipt may arrive after the next call started. We explore one
such repeat, one cancellation, one restart and only the successful text
packet (not reporting errors to the operator). Inclusion is local and
atomic by hypothesis; these checks cannot qualify a SQLite transaction.
***************************************************************************)
CONSTANT Fault
VARIABLE s

Init == s = [starts |-> 0, first |-> <<>>, rows |-> <<>>, repeated |-> FALSE,
             cancelled |-> 0, conflict |-> FALSE, mismatch |-> FALSE,
             deliveredLate |-> FALSE, included |-> <<>>, recovered |-> FALSE]

Open == ~s.recovered /\ s.included = <<>>
Active == Open /\ ~s.conflict
Enter == /\ Active /\ s.cancelled = 0 /\ s.starts < 2
         /\ s.starts = Len(s.first)
         /\ \A i \in DOMAIN s.first : s.first[i].reply # "error"
         /\ s' = [s EXCEPT !.starts = @ + 1]

Cancel == /\ Active /\ s.cancelled = 0
          /\ \E i \in 1..s.starts : s' = [s EXCEPT !.cancelled = i]

Receive == /\ Active /\ s.starts > Len(s.first)
           /\ \E key \in {s.starts, 0}, result \in {"text", "error"} :
                LET r == [attempt |-> s.starts, identity |-> key,
                          source |-> s.starts, reply |-> result]
                    bad == key # s.starts
                    late == s.cancelled # 0
                    stop == bad /\ Fault # "AcceptForeign"
                IN s' = [s EXCEPT !.mismatch = bad, !.conflict = stop,
                          !.deliveredLate = late /\ ~bad,
                          !.first = IF bad THEN @ ELSE Append(@, r),
                          !.rows = IF stop \/ (late /\ Fault = "LoseLate")
                                   THEN @ ELSE Append(@, r)]

Repeat == /\ Active /\ ~s.repeated
          /\ \E i \in DOMAIN s.first :
              LET prior == s.first[i]
              IN \E r \in {prior, [prior EXCEPT !.source = 0],
                           [prior EXCEPT !.reply = "other"],
                           [prior EXCEPT !.identity = 0]} :
                  LET same == r = prior
                      accept == same \/ (Fault = "IgnoreSource" /\ r.reply = prior.reply
                                         /\ r.identity = prior.identity)
                  IN s' = [s EXCEPT !.repeated = TRUE, !.mismatch = ~same,
                            !.conflict = ~accept,
                            !.rows = CASE same /\ Fault = "Duplicate" -> Append(@, r)
                                        [] ~same /\ Fault = "Overwrite" -> [@ EXCEPT ![i] = r]
                                        [] OTHER -> @]

Publish == /\ Open /\ Len(s.rows) = 2
           /\ ~s.conflict \/ Fault = "IgnoreConflict"
           /\ s.cancelled = 0 \/ (Fault = "LastOnly" /\ s.cancelled = 1)
           /\ Fault = "ErrorAsText" \/ (\A i \in DOMAIN s.rows : s.rows[i].reply = "text")
           /\ s' = [s EXCEPT !.included = CASE Fault = "Partial" -> <<s.rows[1]>>
                                             [] Fault = "Swap" -> <<s.rows[2], s.rows[1]>>
                                             [] OTHER -> s.rows]

Crash == /\ ~s.recovered
         /\ s' = [s EXCEPT !.recovered = TRUE,
                   !.included = IF /\ Fault = "ResumePublish" /\ Len(s.rows) = 2
                                   /\ ~s.conflict /\ s.cancelled = 0
                                   /\ \A i \in DOMAIN s.rows : s.rows[i].reply = "text"
                                THEN s.rows ELSE @]

Next == Enter \/ Cancel \/ Receive \/ Repeat \/ Publish \/ Crash
Spec == Init /\ [][Next]_s

ExactReceipt == s.mismatch => s.conflict
FirstOnly == s.rows = s.first
WholePacket == Len(s.included) \in {0, 2}
Ordered == s.included # <<>> => s.included = s.first
TextOnly == \A i \in DOMAIN s.included : s.included[i].reply = "text"
NoLatePublication == s.included # <<>> => s.cancelled = 0
ConflictFences == s.included # <<>> => ~s.mismatch
SilentRecovery == [][s.recovered' => s.included' = s.included]_s

\* Reachability, not safety assertions.
NoRecoveredPair == ~(s.recovered /\ Len(s.included) = 2)
NoLatePair == ~(s.deliveredLate /\ s.cancelled = 1 /\ Len(s.rows) = 2)
NoIdempotentPair == ~(s.repeated /\ Len(s.included) = 2)
NoFrozenPair == ~(s.conflict /\ Len(s.rows) = 2)
=============================================================================

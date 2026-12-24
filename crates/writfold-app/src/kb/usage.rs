//! The `writfold kb` overview (`kb help`), and each verb's lines of it
//! for that verb's `--help`.

pub const USAGE: &str =
    "usage: writfold kb <verb> [args] [--kb DIR] [--budget-tokens N] [--cursor C] [--json]

verbs:
  brief [<project>|--all]          where do we stand (project inferred from the working directory)
  context <id|alias|locator|ticket> [--depth N] [--rel R[,R]]
                                   everything around one record; --rel follows only those
                                   relations (exact names, no subrelations)
  why <id|text>                    why did we decide X (accepted decisions first)
  status <id|project>              the state of one record and what tracks it
  find <text> [--kind K[,K]] [--project P] [--signatures] [--limit N] [--context project=P]
                                   search in tiers: exact ID or alias, normalized name, name
                                   prefix, section heading, BM25 text, substring, one typo
                                   (JSON matched_on names the tier; nothing found may suggest up
                                   to three near names, exit 2); with --kind and no text,
                                   every record of those kinds by ID; --context project=P
                                   offers P's name hits first and adds linked: lines to a
                                   strong hit (never adds or drops a row)
  find --each Q… [--kind K] [--project P] [--context project=P]
                                   several queries in one call: a query row, then its first five rows
  find --where EXPR [--expect none|some]
                                   the asset records an expression holds of, by ID, each with a via:
                                   line: is:KIND (subkinds count) kind:KIND state:S[,S] out:REL[=ID]
                                   in:REL[=ID] has:KEY KEY=V KEY<=N fit:fits|misfit|untyped|free,
                                   `!` before an atom, clauses separated by spaces; a record that
                                   cannot be decided is counted, never shown or dropped; none is
                                   answer=none only when every file read (else answer=unknown, exit 2)
                                   --expect judges the scan as a guardrail: expect=holds exit 0;
                                   violated (rows are witnesses) or unknown exit 2; @record is
                                   the record of a gate run (gate run NAME --record ID)
  find --eval [FILE]               run each query of FILE (.writfold/queries.jsonl) as find does:
                                   hit@1, hit@5 or miss per query (exit 0 only if all hit@5)
  impact <id> [--depth N] [--direction in|out|both] [--rel R[,R]] [--include inferred] [--manifest FILE]
                                   what does changing X touch (bounded walk, frontier stated);
                                   --manifest keeps the members, sorted, with path and digest
  path <from> <to> [--rel R[,R]] [--direction in|out|both] [--depth N]
                                   a shortest path of authored links as hop rows, each citing its
                                   link; none only when the walk was complete, else unknown (exit 2)
  uses <target>                    who relies on a record or a code locator
  timeline <id>                    linked investigations, tickets, decisions, checkpoints by date
  stale [<project>|<path>] [--offline|--cached|--record]
                                   which citations have moved; --cached never starts a checker;
                                   --record writes the checkers' answers to .writfold/checks/
  repos [--missing|--need-blobs]   each cited repository: local, partial or missing, how its clone
                                   was found, its target commit, when it last fetched (exit 2 if missing);
                                   --need-blobs lists the blobs partial clones lack, dir<TAB>blob a line
  index status|rebuild|verify      what the derived index holds; rebuild it; check it equals a rebuild
  check [<project>|<path>]         stale, index verify and the current run's gate status in one
                                   summary (the worst exit code of the three)
  export [--run ID] [--project P] [--repo DIR]
                                   one JSON document (writfold-export/2) of the --json answers a
                                   viewer needs, each with its command and exit; render it any way
  init [DIR] [--example research-policy|delivery|agent|vocabulary|strict] [--dry-run]
                                   make DIR (default: here) a KB: inventory/assets/.gitkeep, and with
                                   --example an editable example policy; create-new only, never commits
  policy                           the policy as it is now (required steps, gates with accept and
                                   item choices, guard rules) and the current run's pin beside it;
                                   identity= is one digest two clones can compare (exit 2 if moved);
                                   left-open rows say what passes because a default is left open,
                                   soaking rows what judges without deciding (left_open=, soaking=)
  policy --paths GATE              the paths GATE's scope covers now, one per row (the declared scope)
  policy --use                     what names each declared skill, gate, agent profile, delivery mode,
                                   tool and guard rule, and which records on this clone name it
                                   (no record on this clone, never unused); always exit 0
  vocab                            the kinds, relations and lifecycles .writfold/vocabulary/ declares,
                                   with instance counts and identity= (no vocabulary: unknown, exit 2)
  vocab check [--since REV]        every asset and relationship that does not fit, and
                                   vocabulary=conforms|misfit|unknown (exit 0, 2; 3 if a file does not read);
                                   --since: state words that left their lifecycle since REV (!vocab=off-table)
  vocab next <id> [--run ID] [--repo DIR]
                                   the changes the record may take now: one step row for each
                                   change its lifecycle lists from its state, the gates it needs
                                   and their standing for this record, and the commands to take it
                                   (no lifecycle: unknown, exit 2)
  lint [PATH…] [--repo DIR] [--deny-warnings] [--records]
                                   every fault of the files you wrote (gates, guards, plans,
                                   delivery modes, kinds, queries.jsonl), each at its line and
                                   column; --records: records' front matter, JSON and citation
                                   tokens. Reads files only (exit 0 clean, 2 errors, 1 usage)
  agent inspect ID [--repo DIR]     an agent profile's closure (skills, tools, plans) and its
                                   digest, or the first fault; read only (exit 3 when refused)
  agent prepare ID --input FILE --out DIR [--retry-of ID] [--by WHO] [--run ID] [--repo DIR]
                                   record an invocation at the run's current step and write a
                                   package for an external harness; starts no model (exit 3 refused)
  runs [--open] [--project P] [--plan] [--key K]
                                   every run: state, place, last checkpoint; --plan adds its position
  runs --idle AGE [--project P] [--plan]
                                   open runs whose last recorded write is older than AGE (7d, 36h)
  delta --mark NAME | --since-mark NAME | --since REV [--where EXPR]
                                   what differs in the KB since a local mark or a commit (exit 2 if
                                   nothing); a mark is local, and session start takes the session's;
                                   --where keeps the changed asset records that match now (as find --where)
  resume [<run>]                   one run: manifest, coverage, rechecks, checkpoint tail
  resume <run> --here              first make it the current run of this session and work tree
  resume [<run>] --packet          the bounded handover: required rows first, cut to --budget-tokens
                                   (local pointers only; a closed run is refused)
  guard status [--ways]           would guard rules pass, deny, ask or nudge for the current run? --ways: the ways past a guard
                                   a read-only judgment, not enforcement; no command is run
  guard check KIND SUBJECT | EVENT  the guard site's decision for one event (its own help: guard check -h)
  guard record KIND SUBJECT | EVENT  record a call for saw: requirements (its own help: guard record -h)
                                   as the hook makes it, for any harness; exit 0 allow, 2 ask, 3 deny
  flow show [ID] [--check FILE]    the text generated from .writfold/flows/ rows; --check exits 2 when a marked block in FILE differs
  guard selftest [--hooks FILE]    prove this host's guards would run: each registered hook command is run
                                   with a probe and must answer; exit 2 on any finding (its own help: guard selftest -h)
  guard log [--rule ID] [--since AGE]
                                   what this machine's hook decided per rule, from the local log;
                                   exit 2 if an audit rule would have refused or never matched

writes (atomic; they leave the work tree dirty for you to commit):
  checkpoint [--run ID | --new-run --project P --task T [--mode M] [--key K]] --note TEXT|--from-draft SESSION
             [--artifact STORE@REV:PATH …]  pointers to what the run made in an attached store
  record ticket <ID> --title T [--assets a,b] [--status S] [--summary S] [--prs p,q]
  record decision --title T --target-source S [--project P] [--references a,b]
                  [--context ..] [--evidence ..] [--change ..] [--why ..] [--origin O]
  record link <type> <from> <to> [--status S] [--evidence e1,e2] [--applicability A]
  record investigation --title T [--trigger TEXT] [--tickets a,b] [--assets a,b]
                  [--alerts a,b] [--signatures a,b] [--summary S] [--question TEXT]
  record asset <ID> --kind K --name TEXT [--owner O] [--lifecycle STATE] [--locator L]
                  [--projects a,b] [--aliases a,b] [--notes TEXT] [--field KEY:TYPE=VALUE …]
                  (use a declared kind when there is a vocabulary; extra fields must be declared
                  on that kind or a parent; TYPE is integer, boolean or string)
  status <id> --set STATE [--by WHO] [--superseded-by ID] [--note TEXT]
                  [--commit REPO@SHA] [--evidence REF [--run ID] [--repo DIR]]
                  [--incomplete]   (a run closed unfinished, with --note, past close_requires)
  status --set closed --idle AGE [--project P] --note TEXT [--dry-run]   (the idle runs that close clean)
  cite make <repo> <path> <a-b> [--allow-dirty] [--sym S] [--ttl T]   (prints a token)
  cite make --kind K key=value …   a checked kind's token from its checker's make (prints it)
  observe --source KIND --locator TEXT --status ok|partial|no-data|not-found|timeout|denied|error
          [--revision R] [--for GATE.ITEM] [--note TEXT] [--cite TOKEN] [--searched TOKEN] [--run ID]
          [--snapshot FILE [--store NAME]]   keep the look's bytes in a pinned store (run, commit, run again)
                                   one look at an outside source, in the run (ok/partial embed a token)

checkers (kinds declared freshness = \"checked\"; writfold-check-<name> on PATH; only stale runs them):
  checker list                     each checked kind: its checker found or absent, and its describe

proposals (record calls not yet made, in a local untracked queue; at most 10 per session):
  propose ticket|decision|link|investigation … [--session S] [--run ID] [--tracked|--local]
                                   the arguments of record; session: --session, else $WRITFOLD_SESSION
                                   --tracked: .writfold/proposals/ in the work tree, to commit
                                   (the default when .writfold/proposals/.tracked exists)
  propose alias TARGET --phrase P  a lookup miss you report: P is looked up again; queued locally
                                   only when TARGET is not in its first five rows (exit 2 otherwise)
  proposals [list] | proposals show|accept|drop <id>
                                   accept replays it through record (refused on a stale citation)

reports about Writfold itself (redacted drafts on this machine; no verb sends one):
  report draft --about A --kind bug|refusal|friction|docs --title T --expected E --got G
                                   [--repro R] [--model M] [--harness H] [--source builtin|mcp|project]
                                   [--session S]; at most 5 new drafts per session
  reports [list] | reports show <id> [--posted] | reports drop <id>
                                   show: the title and body as they would be posted
  reports sent <id> --ref URL      record that you posted it

gates (checks with pinned receipts; definitions in .writfold/gates/<id>.toml):
  gate run <id> [--run ID] [--repo DIR] [--record ID] [--base REV] [--about NAME=VALUE]…
                                   run the command, record one receipt in the run (--record: about that KB record;
                                   --base: the change base for this receipt, for a gate that declares `base`;
                                   --about: once for each name in the gate's about (a value) and about_files (a file);
                                   a gate declaring both: gate run review --about pr=org/repo#12 --about brief=brief.md)
  gate status [--run ID] [--repo DIR] [--about NAME=VALUE]…
                                   per gate and subject: open, satisfied, stale, failed or unknown (--about: one subject)
  gate verify <receipt> [--repo DIR] [--about NAME=FILE]…
                                   re-run the recorded argv at the recorded commit: agree or disagree
  gate attest <id> --statement TEXT --by WHO | gate waive <id> --reason TEXT --by WHO [--about NAME=VALUE]…
  gate withdraw <id> --about NAME=VALUE… --reason TEXT --by WHO
                                   a statement or waiver (never shown as satisfied); withdraw: a subject not to answer for
  gate cover <id> <item> supported REF… | unsupported|not-applicable --reason TEXT, with --by WHO
                                   one checklist item: cited evidence re-grounded on every read;
                                   none-found OBS… --reason TEXT: looks of this run that found nothing
  gate set-aside FILE… --reason TEXT --by WHO [--run ID]
                                   filings that do not read, set aside on the record (never one that reads)
  gate cover <id> --from FILE|- --by WHO
                                   several items from JSON lines, one plan: all rows or none
  gate lines [--run ID] [--repo DIR] [--about NAME=VALUE]…
                                   receipt lines for a commit message (exit 0 only if all are met)

deliveries (offline candidates: the exact payload, checked mechanically; nothing is sent):
  deliver modes [MODE]             what each mode asks for: audience, checks, waivers, deny rules, routes
  deliver prepare --mode MODE --from FILE|- | --part NAME=FILE… [--audience internal|external]
                  [--destination NAME] [--invocation ID] [--run ID]
                                   MODE: pr-comment, slack-summary, or .writfold/deliveries/MODE.toml;
                                   --invocation: the agent invocation this report answers;
                                   --part: a bundle of named parts (a title and a body), each
                                   checked and routed on its own
  deliver check [CANDIDATE] [--mode MODE] [--check NAME] [--run ID]
                                   run the mode's checks and script gates on the payload
  deliver attest|waive [CANDIDATE] [--mode MODE] --check NAME --statement TEXT|--reason TEXT --by WHO
  deliver withdraw [CANDIDATE] [--mode MODE] --reason TEXT --by WHO
                                   the candidate is not meant: it decides no step, the guard never passes it
  deliver payload [CANDIDATE] [--mode MODE] [--part NAME] [--to FILE]
                                   the bytes to post (citation tokens stripped when the mode says so)
  deliver posted [CANDIDATE] [--mode MODE] --ref TEXT --by WHO
                                   record that the payload was posted (a statement; nothing is fetched)
  deliver match --from FILE|- | --part NAME=FILE… [--mode MODE] [--run ID]
                                   are these bytes a ready candidate's payload? (exit 0 only if so)
  deliver status [CANDIDATE] [--all] [--run ID]
                                   each candidate's checks (exit 0 only if all are met)

handoff (a receiver's check, and the receiver itself):
  handoff check --policy REV --candidate REV [--run ID] [--repo DIR] [--base REV] [--about NAME=VALUE]…
                                   every gate .writfold/handoff.toml requires at the policy revision,
                                   judged on the candidate commit from the run's receipts under the
                                   policy's definitions: accepted only on a current mechanical pass
                                   for each (exit 0); a waiver, a skip or a changed definition refuses;
                                   nothing is run (received=unknown on a pass with distinct commits).
                                   --base REV: the base the receiver measures from; a gate that declares
                                   a base is accepted only when its receipt's base is the merge base of
                                   REV and the candidate (else base-differs)
  handoff receive --protected REF --old OLD --candidate NEW [--repo DIR] [--project NAME] [--objects DIR] [--base REV]
                                   OLD and NEW are full commit OIDs. The full ref must point to OLD.
                                   Each gate runs in a fresh checkout of NEW with the
                                   policy's .writfold/, recording into one fresh run;
                                   that run is judged: exit 0 only when received=yes

catalogs (a project's JSON inventory as reviewable asset records; .writfold/catalogs/<name>.toml):
  catalog diff NAME                a Git patch of the asset records the catalog's input wants
                                   (stdout only; nothing is written: review it, then git apply);
                                   an incomplete or conflicting input prints no patch (exit 3)
  catalog check [NAME]             the same without a patch: exit 0 clean, 2 drift, 3 invalid

plans (the run graph; templates in .writfold/plans/<name>.toml; Writfold records, the agent walks):
  plan set <template>|--from FILE [--run ID] [--repo DIR]
                                   splice a template's steps at the run's root (keeps a snapshot;
                                   adds the required steps of .writfold/plans/required.toml)
  plan use <template> [--again] [--run ID] [--repo DIR]
                                   splice its steps before the current step, as its children;
                                   a repeat is a no-op (exit 0), --again adds another copy
  plan status [--run ID] [--repo DIR] [--gates]
                                   each step: done (!stale if a gate no longer holds), current with
                                   what it owes, later; --gates lists gate and checklist item standings
  plan revise --run ID --parent HASH --step PATH … --reason TEXT --by WHO [--repo DIR]
                                   use the full parent from plan status; repeat --step for every open path
                                   in the new order, keeping locked steps and root boundaries in place
  plan compare LOOP --gate G --round N --run ID --at COMMIT
                                   compare the recorded exits at body starts N-1 and N, not progress
  plan again [--run ID] [--repo DIR]
                                   record the next round of the current loop step (loop=<template>
                                   max=N [min=N]); refused once its gates are met or its rounds used
  plan advance [--run ID] [--repo DIR] [--about NAME=VALUE]…
                                   record the current step as done, or refuse (exit 3) naming what it owes
  plan skip --reason TEXT --by WHO [--run ID]
                                   close the current step without calling it done
  plan repin --reason TEXT --by WHO [--run ID] [--repo DIR]
                                   adopt the policy as it is now when it moved since the run pinned it;
                                   with --step PATH --premise ID --revision REV, adopt instead the record's
                                   revision for that one premise of that done step (a statement, not a check)

harness:
  hook session-start|user-prompt-submit|pre-compact|post-compact|stop|session-end|pre-tool-use|post-tool-use|post-tool-use-failure|subagent-start|subagent-stop
                                   a Claude Code hook: event JSON on stdin; always exits 0;
                                   checkpoint drafts stay local until --from-draft confirms one;
                                   pre-tool-use and stop apply guard rules in .writfold/guards/
                                   and the delivery guard (.writfold/deliveries/guard.toml);
                                   with neither, they open nothing; post-tool-use names deliver posted

The KB root is --kb, else $WRITFOLD_KB, else the nearest directory above the
working directory holding inventory/assets/. Git is $WRITFOLD_GIT or git on PATH.
--at COMMIT (brief context why find status impact path uses, and required by plan compare): the KB's files at that commit,
from Git's objects; no citation verdicts; exit 3 if COMMIT names none or predates the KB.
Without --run, the current run is the session's ($WRITFOLD_SESSION; the session-start
hook exports it), else the enclosing work tree's, else the clone's shared pointer.
Exit codes: 0 complete, 2 partial/unknown/stale (or a gate not satisfied), 3 refused (or write conflict), 1 error.";

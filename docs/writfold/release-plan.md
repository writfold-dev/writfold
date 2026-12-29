# Release plan

> **Status:** the order of releases from 27 December 2026, after one curation of six design studies (the harness calculus, agents and messages, the ontology and its language, many writers on one KB, the terminal interface, and an outside critique of the architecture). It replaces the table in [#922](https://github.com/writfold-dev/writfold/issues/922). The milestones on GitHub hold the issues; this page holds the order and the reasons. Change it in the commit that changes the order.

## What decides the order

1. What was planned goes first, unless a study changes it. Then the studies, before any other new feature.
2. A wrong answer goes before a new screen.
3. A move and a change of behaviour never ship in one release.
4. **The proved core changes in three releases and in no other:** v0.6.0-dev.91.8, v0.6.0-dev.92.1 and v0.6.0-dev.93.3. Each needs one proof run of several hours. A kernel that a later release needs is proved there as a rider, called by nothing, and wired later without a proof run. A rider needs a finished proof on the day of the cut; if it has none it moves to the next of the three, and nobody waits for it.
5. Every release ships something a person can notice, or one fault less. Small ones, often. Lanes that share no file are built side by side, and a lane that is ready goes out alone: numbers follow the order in which things are ready.
6. A record's new keys are additive and are written before a rule reads them. The files of a run and the files of a vocabulary each change form once, and one command, `kb migrate`, upgrades an existing KB.

## The releases

Size is S, M or L for the whole release. "First" is what is proved or modelled before the code.

| Release | What a person notices | Issues, in building order | Size | Proof run | First | Side by side | Done when |
|---|---|---|---|---|---|---|---|
| dev.91.7.4 | out on 27 December 2026: one thing done in two ways gives one answer | tracker #1672 | | no | | | |
| dev.91.7.5 | out on 27 December 2026: small repairs, counted terminal gates, scrolled transcript | #1806, #1807, #1821, #1822, #1835, #1836, #1850, #1874 | S | no | | | published (`v0.6.0-dev.91.7.5`) |
| dev.91.7.6 | out on 27 December 2026: children do not wait for each other; fast non-kernel release cuts (tauten deferred in preflight when claims fresh, preflight cached per commit) | #1837 with first part of #919 (closes #1829); review #1870; #1890 (first slice) | L | no (the rounds are in the driver, which is not extracted) | `AgentLoop.tla` into `spec/` | beside dev.91.7.7 and dev.91.7.8 | published (`v0.6.0-dev.91.7.6`) |
| dev.91.7.7 | out on 27 December 2026: the KB commits what it wrote; a secret is refused before it is written; fewer Git starts in `gate run`; the vocabulary printed on one page in its language, with colours in editors | KB: #1724, #1824, #1781 with #1760 · gates: #1845 · vocabulary: #1761, #1854, #1816, the page of #1762 | M | no | `KbCommit.tla` into `spec/` | the three lanes; each may go out alone | published (`v0.6.0-dev.91.7.7`) |
| dev.91.7.8 | out on 27 December 2026: an idle harness sleeps; a word arrives in half the time; Enter shows the turn at once; command lists share one matcher | loop: #1793 with #1828 (after #1806 and #1807 of dev.91.7.5) · words: #1685 | M | no | `HarnessWake.tla`, `HarnessStamp.tla` into `spec/` | beside dev.91.7.6 and dev.91.7.7 | published (`v0.6.0-dev.91.7.8`) |
| dev.91.7.9 | Moves only: nothing | #1658, #1393, #1395 parts 1 to 4 | L | no | | cut when the KB lane is quiet | the stop rule's number, before and after |
| **dev.91.8** | Focused proof cut 1 (`v0.6.0` track): wrong answers fixed, one authority, unblocking riders only | holds the cut: #1351, #1352, #1353 (clears #1431), #1284, #1597, #1660 with #1789, #1692 (guarding), #1702, and the wrong answers #1818, #1812, #1773 (with #1670) · unblocking riders: #951 with #1745, #1717, sort row of #1774, #1601, #1651 | L | **yes, first** | each kernel's laws and mutants, tried when it merges | every kernel on its own branch | claims recorded, both gates satisfied |
| dev.91.8.1 | Work at several machines: entries of one run merge, `kb sync`, `kb migrate`; `kb policy` lists what would be owed | #1774, #1825, #1783, #1778 · #1846 | M | no | `KbUnion.tla` (planned) into `spec/` | built beside dev.91.8, so that it goes out right after it | two clones merge in both orders; a sync never forces |
| dev.91.8.2 | Who said it counts: a setting aside that nobody vouches for sets nothing aside; proposals are tracked; a push by itself where allowed | #1847, #1780, #1779 | M | no | (#1717, in dev.91.8) | the two lanes | the RFC's run as a test |
| dev.91.9 | Boundaries carry evidence, frame checks, and in-process read-only Git via `gix` | #1394, #104, #1396, #1667, #1894 (`gix` reads) · #1399, #1400, #1799 · #1695, #1742 | L | no | `gix` RFC (#1894) | the three lanes | as in its milestone |
| dev.92 | A session that goes on by itself: background commands, goals over turns, cut inside a turn, `@` on `words` | #989, #950 · #1602, #1603, #1652, #1604 · #1588 · #1686, #1687 (pure part) · #1678 · #987 | L | no | (#951, #1601, #1651, #1597, in dev.91.8) | the four lanes | as in its milestone |
| dev.92.5 | One owner of the screen: two races gone, Esc with a stalled terminal | #1795, #1796, #1797, #1794 · #1800, #1803 | L | no (a proof project of its own, minutes) | `Owner.lean` | #1795 at any time | a recording of the queue passes in every order |
| **v0.6.0** | **Stable release (drop `-dev`):** shipped 29 December 2026 (`v0.6.0`) | #113, #178, #253 (`#48`/`#987` in `Needs the owner's account`) | S | `--full` | | | published (`v0.6.0`) |

### Second wave (`v0.7.0` track, renumbered from `v0.6.0-dev.92.*` on 29 December 2026)

| Release | What a person notices | Issues, in building order | Size | Proof run | First | Side by side | Done when |
|---|---|---|---|---|---|---|---|
| **v0.7.0-dev.1** *(was dev.92.1)* | Core/KB proof cut: ontology rules (Law Q), `.vocab` calculus, run/plan folds, crawl border laws | holds the cut: #1757, #1758, #1814, #1755, #1756, #1763, #1775, #1776 · riders: #1722, #1694, #1214, #1635, #1619, #1859 | L | **yes, Core** | `RunGraph.tla`; rule core mutants | every kernel on its own branch | claims recorded, both gates satisfied |
| **v0.7.0-dev.2** *(was dev.92.2)* | The vocabulary in `.vocab` language + Alloy rules wired + crawl border wiring | vocab: #1815, #1759, #1762, #1765 · crawl: #1618, #1620, #1621, #1622 | L | no | (in v0.7.0-dev.1) | beside v0.7.0-dev.3 | `kb migrate` on a TOML vocabulary keeps `identity=` |
| **v0.7.0-dev.3** *(was dev.92.1.1)* | Harness proof cut: term calculus, multi-file `edit`, `run` facts, harness riders + `#1627` | holds the cut: #1735 (review #1871), #1844, kernels of #1838 and #1839 · riders: #1736, #1740, #1841, #1081, #1084, #1404, #1584, #1193, #1429, #1576, #1591, #1627 | L | **yes, Harness** | `Term.lean` first | every kernel on its own branch | claims recorded, both gates satisfied |
| **v0.7.0-dev.4** *(was dev.92.3)* | Agents have one name, rest and are continued; `tokio` I/O shell in `writfold-agent` | #1895 (`tokio` RFC + I/O shell), #1838, #1839, #1066, #1843, #530, #1743 | L | no | `tokio` RFC (#1895); lent tree & replay property | beside v0.7.0-dev.2 | as in #1839 |
| **v0.7.0-dev.5** *(was dev.92.4)* | A message from outside reaches any session; the hand-over; children ask | #1082 with #1083, #1840, #552, #1804 | L | no | (#1081, in v0.7.0-dev.3) | | the fourteen cases of #1083 |

After these (`v0.7.0` track): `v0.7.0-dev.6` (was dev.92.6) the harness file in one grammar, kept folders and push (#1354, #1677, #1314, #1313, #858, #1688) plus Followed Flows wave 1 (#1882, #1883, #1884, #1885, #1889), `v0.7.0-dev.7` (was dev.92.7) the journal as a contract and `kb why PATH:LINE` (#1406, #1514, #920, #1405, #1612), `v0.7.0-dev.8` (was dev.92.8) pictures as content (#1592, #1593, #1577, #1578, #1598), **`v0.7.0-dev.9` (was dev.92.9) `compose`, first half** (#1863 step 0: Starlark/`starlark-rust` guest held to its bounds with ten model scripts, then #1864: look and answer; no proof run), `v0.7.0-dev.10` (was dev.93) pastes, nested flows & polish (with #1798, #1802, #1886), `v0.7.0-dev.11` (was dev.93.1) providers, `v0.7.0-dev.12` (was dev.93.2) the installer, **`v0.7.0-dev.13` (was dev.93.3) one `change`, the proved driver, and flow calculus + bridge** (#1737, #1741, #1748, #1842, #1744, #1738, #1739, #1747, the rest of #919, #1749, #1887), **`v0.7.0-dev.14` (was dev.93.4) `compose`, second half & ordinary KB/reflection flows** (#1865, #1888), then `v0.7.0-dev.15`..`dev.19` (was dev.94..97, dev.101) and **`v0.7.0`**. Release friction is tracked in `Release speed` (#1890, beside #365).

## Why this order

- **Early, because it needs no kernel:** children that do not wait (dev.91.7.6), a KB that commits its own writes (dev.91.7.7) and a harness that sleeps (dev.91.7.8) go out before the first proof run or beside it. Each was measured as a cost of daily work.
- **The moves stay before the first proof run** and before the files of a run change, so that new code is written once, on the moved files.
- **dev.91.8 is full.** It holds what was planned and three wrong answers. Everything else that needs a proof has a place in dev.92.1, so nothing is pushed into the first run.
- **Work at several machines follows the first proof run at once.** Its builder starts beside the proof run; only the sort row of #1774 rides it.
- **The author of a word (dev.91.8.2) comes before the goal's steps (dev.92):** both are about whose word counts.
- **The vocabulary language is met early and upgraded once.** The printer, the editors and the reference page (dev.91.7.7) read today's vocabulary and change no file. The reader may run beside today's TOML as a check. Files change in dev.92.2, through `kb migrate`, together with the path that gives an identity.

## How the six designs fit: the seams, each ruled

1. **Two loops.** The engine's event loop (#1837) owns `crates/writfold-harness/src/drive/`; the interface's loop (#1793) owns the waits in `apps/writfold-agent/src/live.rs` and `live/play.rs`. The 5 ms turn of the driver goes with #1837 (#1829). Later the interface has one queue (#1796) and the engine one inbox; a message from outside (#1082) enters the engine and reaches the screen as a view.
2. **Background tasks.** The kernel of #951 takes a kind and an owner (#1745) before it is proved, so it is proved once. The old wiring stack was built on rounds and is rebuilt on the event loop, with `wait` on a set and `stop` over handles; children in the background (#1839) add no second pair of verbs.
3. **What a record says.** `author` (who wrote it) and `saw` (what its writer had seen) are additive keys. "What nobody saw decides" is one function in the core, used by receipts (#1818), by a `done` and a `skip` (#1775) and by a run's state (#1776). `saw` is written from dev.91.7.7 and read from dev.91.8; an older binary ignores it, and its receipts are read by their number.
4. **A run's files change twice at most:** what needs no kernel in dev.91.8.1 (entries, the month's folder, no machine's path), the two folds in dev.92.1. Old runs read as before.
5. **A receipt's keys** (`saw`, `author`, the pins of #1667, `about` of #1215) are entered in one table, once (#1845).
6. **The table of acts of #1717 is closed,** so it takes the rows of #1780 and #1776 before it is frozen.
7. **One `change`.** #1724 ships now in the shape of the ref's performer, with no kernel of its own; #1737 adopts it. The fast-forward of #1313 becomes #1738. The one authority (#1345) is the judge of the calculus; no second one is built.
8. **Names.** The agent and task addresses of #1743 follow #1838 (the path is the one name).
9. **A file that does not read.** #1789 rides dev.91.8 beside #1660; the step of #1830 is built once, inside #1757.
10. **One upgrade** for the vocabulary and the layout: dev.92.2. The three keywords of #1755 and #1756 are not shipped ahead in TOML.
11. **Journal readers.** Internal consumers (#1843 in dev.92.3, #1797 in dev.92.5) read through `writfold-harness`'s single journal reader; #1406 (dev.92.7) formalizes and versions that contract for external programs.

## Accepted on 27 December 2026

| RFC | Pull request | Reason |
|---|---|---|
| The harness calculus; one change over three stores; terms before a guest; the surface a model sees | #1750 to #1753 | the referee's verdict; the draft checks; no behaviour changes by itself |
| Agents and messages | #1831 | acceptable after one correction, which is in; it opens nothing in the calculus |
| Rules over records; the record format and the layout; the vocabulary language | #1766 to #1768 | the referee's verdict; the owner adopted the language |
| Many writers, one knowledge base | #1785 | the referee's verdict; measured; the first slice needs no kernel |
| One owner of the screen; a place in the transcript; reading a long session | #1808 to #1810 | the referee's verdict; measured; each step ships alone |
| Who said it; a run without a plan; one vocabulary, one graph | #1716, #1723, #1727 | accepted before; placed here. The parts of #1727 are cut when dev.92.1 is frozen |
| Flows that were followed (skill, gate, flow; three calculi, one bridge) | #1881 (`eb77e7d86`) | finalized with loop law L11 and trace laws L5'/L10 in `FollowedFlow.lean` (12/12 mutants killed); scheduled post-`v0.6.0` (#1882–#1889) |

## Not now

- Closed: #1088 (part of #1082), #1830 (built inside #1757).
- In the backlog, each with its reason on the milestone: the exchange in place of the rename (#1832), styles as spans and links (#1801, #1805), a second opinion as a flow (#1791, after #1839).
- In Later: `kb commit` for a KB inside a code repository (#1784, if asked for), closed runs out of the work tree (#1782, a study), two callers with no session (#1823), a shape gate for this repository (#1728), the measurement of a late skill (#1730).
- Not taken, by the studies themselves: a grid of cells, live messages between machines, a general Datalog engine, runs on refs of their own. (A scripting guest was later accepted by the owner as `compose` in dev.92.9 / dev.93.4, #459.)

---
rfc: "2026-12-03-compact-public-website"
title: "A smaller public website: one journey, four pages, measured size budgets"
status: accepted
implementation: complete
authors:
  - chatgpt
created: 2026-12-03
updated: 2026-12-03
issue: "https://github.com/writfold-dev/writfold/issues/346"
milestone: "Website: compact site"
supersedes: []
superseded_by: []
blocked_on: []
---

# RFC: A smaller public website

## Summary

Owner reports that writfold.dev has become disorganized and asks to reduce its size. Keep the folded-W brand, static HTML/CSS, existing theme, publication manifest and no-third-party approach. The site explains the product, not every implementation detail. Product docs in Git remain canonical. #113 retains stable-cut continuity copy and social-card work; #346 owns information architecture and #347 owns measurement/budget/build cleanup. Implementation target: [website repository](https://github.com/writfold-dev/writfold-dev.github.io). This proposal does not publish anything.

## Proof obligations

None: copy, static generation, navigation, measured byte budgets and site packaging only. No new Writfold decisions. A claim of assurance must point to the existing law/claim, named release and proof or test evidence; never infer proof from a website example.

## Observed baseline (website source at dev.60)

[Publication allowlist](https://github.com/writfold-dev/writfold-dev.github.io/blob/main/scripts/package.py): 13 substantive HTML pages (index, how overview + ten part pages, status), six historic redirect stubs, 404, installer and local assets. [Generator](https://github.com/writfold-dev/writfold-dev.github.io/blob/main/scripts/build_pages.py): 1,026 lines, about 123 KB text, contains navigation, page copy, examples, release log and FAQ. index.html ~46 KB, how.html ~22 KB, status.html ~73 KB with 131 list items, assets/site.css ~34 KB. These are inspected source lengths, not deployed payload or network metrics. Live site was unavailable to the reviewer; measure packaged artifact and actual rendered routes before implementation. README describes an intentional five-minute introduction but release history and detail have grown beyond that.

## Proposed navigation and content

```text
Writfold             Quickstart   Concepts   Assurance   Docs ↗   GitHub ↗
─────────────────────────────────────────────────────────────────────────
Keep agent work moving across sessions.
Git-native knowledge, governed execution and evidence you can revisit.
[Install]  [Five-minute quickstart]
Knowledge → Plan → Governed execution → Evidence → Reviewed improvement
One short, real example showing a fresh session resuming.
Remember / Verify / Improve  (one sentence + link each)
Git authority · local index · works with your agent
Preview version · Linux/WSL · release notes ↗
```

Four substantive pages maximum; choose paths that minimize churn and preserve meaningful deep links. Docs directly links product docs/guide/README.md; GitHub is external; Releases/roadmap link to GitHub (no duplicate release log).

| Page | Job | Budget (visible words, excluding code) |
|---|---|---:|
| Home (/) | value, install, one evidence-backed illustration/example, 3 capabilities, preview | 450 |
| Quickstart | one five-minute release-binary journey; install/init, recover knowledge, plan/check, handover, reflection; exact commands with short expected output | 900 |
| Concepts | one model: taxonomy/ontology/KB, plan/skills/tools, gates/policy/delivery, citations/premises, evidence and reviewed improvement; links to canonical guides | 1,200 |
| Assurance | one clear proved/tested/trusted boundary, partial/unknown semantics, receiver enforcement limits, reproducible results and links | 800 |

No exhaustive inventory, FAQ dump, roadmap history, RFC index or release-by-release prose on these pages. Detailed command reference, full file layouts, recipes, proof registers and architecture belong in the existing repo. Only describe exercised capabilities as present. #332/#146 and lesson reuse remain planned until demonstrated; reflection is not automatic learning. No promise that models are deterministic or unseen calls are checked. The current site hero direction (Remember/Verify/Improve) is useful, but subordinate all to one journey. Avoid duplicating that journey on home and quickstart: home shows only one excerpt.

## Disposition map

| Current route | Proposed action |
|---|---|
| / | shorten and retain canonical homepage |
| /how.html | use as Quickstart or redirect to new canonical route |
| /how/{gates,plans,policy,skills,guards,delivery}.html | concise governed execution anchor on Concepts; detailed guides in product repo |
| /how/ladder.html | Concepts#knowledge; link canonical ontology ladder/journey guides |
| /how/{sessions,stores,checkpoints}.html | Concepts#continuity and canonical guides |
| /status.html | redirect to Assurance/preview strip with Releases and Issues links; archive detailed log in existing product changelog, not another site page |
| six old stubs / 404 | keep minimal useful redirects; verify no broken target, no JS required |
| /install.sh | keep exact release checksum and URL semantics |

Map existing useful anchors before removal. Use minimal static meta-refresh + visible link for redirect stubs where host does not support redirects. Do not count stubs as substantive pages or discard source history. If retaining a useful old deep link requires a small redirect, preserve it.

## Technical design and size

No framework, client router, remote fonts, analytics or runtime highlighting. Continue static authoring-time highlighting where useful. Eliminate the repeated left rail, duplicated capability tables and release log; remove unused CSS/rail JS once redirects work. Share head/header/footer and release metadata; keep authored copy separate from page generation where simpler, count both in source metrics. Keep a small allowlist, manifest and reviewed generated pages. Use the existing terminal subset fonts only when capture needs them; compress social asset without degrading identity; no unnecessary diagrams. Preserve version/source commit pin and install.sh verification.

Baseline and after measurements from the same packaged allowlist: per-file raw bytes, sum of substantive HTML, deterministic gzip/Brotli if available, CSS and JS, separate fonts/social asset/installer/redirects; local browser cold requests/transfer with explicit compression and cache settings, not a claim about production latency. Report actual before/after, methodology and commit. Provisional budgets (owner may approve measured exceptions):

- >=50% reduction in substantive HTML raw bytes; home <=20 KiB raw.
- CSS <=20 KiB; total site JS <=5 KiB.
- Cold homepage <=70 KiB compressed transferred bytes, excluding crawler-only social image; include actually loaded fonts/assets.
- >=35% reduction in combined generator and authored page-copy bytes, counting extracted template/data files too; no hiding size by moving copy.
- Four substantive pages or fewer and editorial budgets above.

#347 adds a deterministic offline budget check/report to existing packaging review, tests oversized/unlisted assets and records reasons for exceptions. Build still does not fetch or render product docs at publish time.

## Acceptance and rollout

1. Inventory current routes, repeated copy, links and package size; establish measured baseline. Review route map and home/quickstart sketches with owner. Preserve #113's release work and existing publish workflow.
2. Implement the four-page architecture on a website-repo review branch; one real demo recorded from named release with traceable capture, no fictional receipts or proven behavior beyond evidence. Keep source guides unmodified unless correcting genuine errors.
3. Measure and simplify build/assets; refresh allowlist and manifest through existing scripts. Test every route and redirect, anchors, 360/1440 widths, keyboard/skip/focus, light/dark/system, 200% text zoom, disabled JS and terminal glyph alignment. No third-party calls. Verify packaged output and installer pin.
4. Owner reviews before publication. Report actual page/word/byte reductions, remaining exceptions, and any unbuilt capabilities. No deploy or release commitment in this RFC.

## As built (3 December 2026)

Four pages: `/`, `/quickstart.html`, `/concepts.html`, `/assurance.html`; every older page deleted with no redirect. Release log, roadmap, FAQ and status page removed from the site; their single copies are `docs/guide/changes.md`, the GitHub milestones and the guides. `scripts/check_site.py` (run from `package.py`, so `scripts/release site` and `pages.yml` both refuse) enforces the budgets and checks links, anchors, duplicate IDs, unlisted assets and off-origin URLs; `scripts/test_check_site.py` plants an oversized page, an unlisted asset and a broken anchor. Measured at the switch: 4 pages, 1,828 visible words (budget 3,350), page HTML 83,388 B (115 KiB), cold home 8,922 B gzip with no font (20 KiB), whole publication 190,561 B (256 KiB). `scripts/release site` now stamps `VERSION` and `RELEASED` itself; a release changes no other site copy.

## Decision log

- 2026-12-03: owner requested a smaller site and better organization. Proposed four substantive pages and provisional budgets from source inspection; draft, no publication or automatic acceptance.

- 2026-12-03: accepted by the standing rule (#359 grooming) and built in milestone "Website: compact site" (#351–#356, #347), live at writfold.dev from the v0.6.0-dev.63 site release. Budgets tightened from the draft where the old site already met them (cold home 20 KiB, JS 3 KiB, generator 80 KiB). Owner, same day: no redirect stubs for old addresses (only the owner visits), and the site stays minimal, linking to `docs/guide` on GitHub for detail instead of restating it.
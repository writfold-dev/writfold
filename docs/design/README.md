# Harness design reference

What the Writfold harness looks like, and the rules behind it, for anyone (human or agent)
changing its terminal UI. The decisions are in the RFCs; this folder is the picture and the
short rules, so a change can be checked against them without reading 1,200 lines of RFC first.

## Using it

Before a change to what the harness draws (a row, a glyph, a colour, a key, a box, a width):

1. Find the screen in [screens.md](screens.md), [commands.md](commands.md), [agents.md](agents.md), [status.md](status.md), [usage.md](usage.md), [start.md](start.md), [select.md](select.md), [sticky.md](sticky.md), [login.md](login.md), [paths.md](paths.md), [approval.md](approval.md), [modes.md](modes.md), [effort.md](effort.md), [statusline.md](statusline.md), [pastes.md](pastes.md), [waiting.md](waiting.md), [show-plan.md](show-plan.md), [goal.md](goal.md), [picture-input.md](picture-input.md) or [decisions.md](decisions.md) and read its
   state: what is built and what is open work.
2. Check the change against [language.md](language.md) and use only tones from
   [palette.md](palette.md). The palette is closed; a new tone is an RFC change.
3. If the change moves a screen, edit its source in `src/`, run `python3 docs/design/render.py`,
   and commit the text and the regenerated SVGs and pages together. `render.py --check` fails
   when they differ.
4. If the change contradicts the [final-design RFC](../rfcs/2026-12-18-harness-final-design.md) or the
   [operator decisions RFC](../rfcs/2026-12-18-operator-decisions.md), amend the RFC in the same
   change. The RFCs are the authority; this folder follows them.

The golden frames the harness tests against (#557) are the executable form of these rules; the
frames here are the readable form.

## Index

| Page | What it holds |
|---|---|
| [language.md](language.md) | The design language: layout, the one line that moves, receipts, refusals, boxes, colour, widths, keys |
| [palette.md](palette.md) | Every tone and fill with its meaning and hex, where it lives in code, and where the site differs |
| [syntax.md](syntax.md) | The colours of code, on the dark ground and in 16 colours, and what colouring never changes |
| [screens.md](screens.md) | The 31 screens of the final design, at 100 columns, one at 60 and one in ASCII |
| [commands.md](commands.md) | The daily commands as planned on 22 December 2026: the one list under the prompt, `/status`, `/usage`, `/skills`, `/model`, `/resume`, `/tree`, `/compact`, `/diff`, the instructions block and the commit box; then, planned, a report about the tool: its draft, `/reports` and the box that sends one; last, planned, an answer with markdown at 80 and 60 columns, in ASCII and while it arrives |
| [agents.md](agents.md) | The rows under the status box: an agent row with its time and tokens in a column at the right edge, at 100 and 60 columns and in ASCII, an opened agent and a spawn in the transcript |
| [usage.md](usage.md) | `/usage` as a screen: built, its Session tab, at 100 and 60 columns, before the first request, without colour and on a short terminal; planned, the Overview in two columns from 96 columns and in one below it, the limits, the calendar of use by day, the Models tab and the day cell three ways |
| [status.md](status.md) | The rows of background tasks (planned); the status box it drew is replaced by [statusline.md](statusline.md) |
| [start.md](start.md) | Starting in the wrong place: the refusal in the home folder with the list of projects, a folder that is not a repository, and a run that is about another checkout |
| [select.md](select.md) | Selecting and copying: the selection, the words that confirm or refuse a copy, what a copy holds, and the pager |
| [sticky.md](sticky.md) | Sticky prompt bar ([#1907](https://github.com/writfold-dev/writfold/issues/1907), [#1908](https://github.com/writfold-dev/writfold/issues/1908)): 2-row pinned prompt header in full screen and the `Ctrl+O` output pager, width-tier badges, `PRE-CUT` / `REWOUND` states, 2-row arrival clearance, and ASCII / `NO_COLOR` fallback |
| [login.md](login.md) | `/login` as built ([#1120](https://github.com/writfold-dev/writfold/issues/1120), [#1122](https://github.com/writfold-dev/writfold/issues/1122), [#1123](https://github.com/writfold-dev/writfold/issues/1123), [#1204](https://github.com/writfold-dev/writfold/issues/1204)): OpenAI, Kimi Code (place choice first) and Z.ai (GLM, mandatory plan-policy notice before plan key), checking with remaining-quota windows, 401/403/timeout outcomes, single-provider sign-out, 80/60 columns, and ASCII / `NO_COLOR` |
| [providers.md](providers.md) | A proposal of 23 December 2026, not built: several providers. `/login` as a screen, `/model` by provider with the effort on the row, `/usage` with what is left on top, a subagent on another provider, and the status line; [one picture](providers/story.svg) tells it in eight moments, from `src/providers.story.txt` |
| [paths.md](paths.md) | Planned, not built ([RFC](../rfcs/2026-12-23-paths-in-the-prompt.md), 23 December 2026): `@` paths in the prompt. The list before and while you type, folders, ignored files, a very large repository, a picked path and its lines, what the transcript says was attached and what was not, a queued message, 60, 80 and 120 columns and ASCII, the keys, and what was decided; [one sheet](paths/onepage.svg) shows the main frames |
| [decisions.md](decisions.md) | The operator's boxes: ask, permission, tool roots, auto mode, a child's request |
| [approval.md](approval.md) | A proposal of 22 December 2026 for those boxes, not accepted yet ([#966](https://github.com/writfold-dev/writfold/issues/966)): a filled tab for each request, Yes / No / Other, checkboxes, a review before several answers are sent, the keys, 60 columns, without colour and ASCII, and the tab look that was not chosen |
| [install.md](install.md) | The installer, planned ([#1150](https://github.com/writfold-dev/writfold/issues/1150)): the plan in one glance, a row a file, the list of optional things, the last rows with one next step, an update, no terminal, the refusals, 60 columns, ASCII, `--dry-run` and uninstall |
| [modes.md](modes.md) | A proposal of 24 December 2026, not built: how much the agent asks. The mode and its words on the status line, the switch, `/mode`, work folders and worktrees, the outside, push and network boxes, one yes for several requests, and a session without a sandbox, at 120 and 80 columns; [one picture](modes/overview.svg) shows them all, from `src/modes.overview.txt` |
| [effort.md](effort.md) | `/effort` as a slider, and `/model` with the same slider under its list ([#1375](https://github.com/writfold-dev/writfold/issues/1375)). The level in use and the cursor, the model's own default beside the scale, three to seven levels, a model that takes none, what the transcript and the status line say, the same slider in `/model`, 60 columns, ASCII, and three variants; [one picture](effort/overview.svg) shows them all, from `src/effort.overview.txt` |
| [statusline.md](statusline.md) | Decided on 24 December 2026 and built ([#1380](https://github.com/writfold-dev/writfold/issues/1380)): the rows under the prompt in three columns (where I am, how it runs, what is left), next to the box it replaced. Every state, the four modes, the effort, a plan and a context that run low, one place for news with an update that waits for a restart, the keys of every state, several providers, every width from 200 to 40 columns, a short terminal, ASCII, a light terminal with the light table of tones, and the two variants that were not chosen; [one picture](statusline/overview.svg) shows them, from `src/statusline.overview.txt` |
| [pastes.md](pastes.md) | A proposal of 25 December 2026, not built ([#918](https://github.com/writfold-dev/writfold/issues/918)): a long paste stands in the prompt as one word, `paste 1 · log · 180 lines`. The cursor on it with a card of its first and last lines, unfolded in place and edited, several pastes, a diff, a table, one long line, an `@name` in a paste, after sending and in the pager, too large, control characters, 60 and 40 columns, a short terminal, ASCII, and the two styles it was compared with; [one picture](pastes/onepage.svg) shows them, from `src/pastes.onepage.txt` |
| [waiting.md](waiting.md) | A proposal of 25 December 2026, not built ([#950](https://github.com/writfold-dev/writfold/issues/950)): one word on the status line, `working`, `waiting`, `asking` or `idle`, while something runs beside the turn, and agents, tasks and watched outside jobs in one table under it. A story in seven steps with an agent that wakes by itself, a watch opened and stopped, typing while it waits, a question while others run, after the last wake, 80, 60 and 40 columns, a short terminal, ASCII, and the two styles it was compared with; [one picture](waiting/onepage.svg) shows them, from `src/waiting.onepage.txt` |
| [goal.md](goal.md) | Mocks of 26 December 2026, not built ([#460](https://github.com/writfold-dev/writfold/issues/460)): `/goal`, which holds a session to an end. The box that sets it, a goal with a command, the row over the status line and the terminal's title, a question in between, an early end, waiting and held with the reason, the agent's claim and your answer, reached, `/goal` alone, what the first step shows, 80 and 60 columns, the light table, and, not chosen, one other variant each for the row and for the claim; [one picture](goal/overview.svg) shows them, from `src/goal.overview.txt` |
| [picture-input.md](picture-input.md) | Mocks of 26 December 2026, not built ([#1575](https://github.com/writfold-dev/writfold/issues/1575)): a picture that goes to the model. Picked with `@` and its row, the agent looking at what it has drawn, pictures that were taken out and why, pictures that do not go, and, for later, one that is pasted; [one picture](picture-input/overview.svg) shows them, from `src/picture-input.overview.txt` |
| [show-plan.md](show-plan.md) | Mocks of 26 December 2026, not built ([#1646](https://github.com/writfold-dev/writfold/issues/1646) has the goal over a plan): `/show-plan`, the run's plan over the whole screen. Three ideas for the main picture, the spine to be taken; for it 160, 120, 80 and 60 columns, 25 steps folded, stale, skipped, failed, a loop, with and without a goal, no plan, a turn that runs, leaving, and a row over the status line; [one picture](show-plan/overview.svg) shows them, from `src/show-plan.overview.txt` |
| [history.md](history.md) | The three layouts that were not chosen (Quiet, Workshop, Ledger), kept as history |
| `src/*.txt` | The frames as text: one row per line, a tone letter then the text |
| `screens/`, `commands/`, `agents/`, `status/`, `usage/`, `start/`, `select/`, `sticky/`, `login/`, `providers/`, `paths/`, `approval/`, `install/`, `modes/`, `effort/`, `statusline/`, `pastes/`, `waiting/`, `show-plan/`, `goal/`, `picture-input/`, `decisions/`, `history/` | The generated SVGs, one per frame |
| [render.py](render.py) | Turns `src/*.txt` into the SVGs and the four pages; standard library only |

## The source format

A row is a tone letter, a space and the text. The letters: `p` plain, `c` a call or prompt, `w` a
call still running, `g` a receipt, `q` a partial receipt, `r` a refusal or failed call, `y`
`next:`, `d` dim, `h` a host block, `a` an agent row, `-` and `+` diff rows, `s` and `t` the two
status lines (`{>}` sends the rest of a `s` row to the right edge), `m` a dim row that holds a meter or
day cells (`▰` and `▁▃▅▇` amber, `▱` faint), `k` a row of the model's text after markdown (`**…**` bold with its marks gone, backticks and the `│ ┆` code gutter faint), `b` a row of the operator's
box, `x` a row written with its tones (`{dim:text}`, `{f:…}`, `{ac:…}`, `{am:…}`, `{ok:…}`, `{err:…}`, `{warn:…}`, `{ho:…}`, `{code:…}`, `{h1:…}` to `{h3:…}` the heat steps; `{b:…}` bold, `{sub:…}` bold and dim, `{em:…}` slanted, `{rev:…}` reversed; `{here:…}`, `{wait:…}`, `{yes:…}`, `{no:…}`, `{leaf:…}`, `{open:…}` a tab with its fill; `{>}` sends the rest to the right edge; a leading `{band}`, `{focus}`, `{leaf}` or `{leaffocus}` fills the row), `l` a row of the list under the prompt (`❯` the focused row, `-` one that cannot be picked; cells are
parted by two spaces), `=` a rule, `~` a note that is not terminal output. The head of a row (`●`, `⎿`, `❯`, `✗`)
decides which parts take which tone; `render.py` has the rules, and a row that cannot wrap fails
the render. A page listed in `PAGES` of `render.py` (`agents`, `status`, `usage`, `start`, `select`, `sticky`, `login`, `approval`, `paths`, `install`, `modes`, `effort`, `statusline`, `pastes`, `waiting`, `show-plan`, `goal`, `picture-input`) carries its own title and introduction before its first scene. A scene whose head ends in `| sheet` is also drawn on that page's `onepage.svg`. The SVGs use monospace text and no external fonts; each run is placed at its own cell
so the columns line up in any monospace font.

The mocks come from the writfold-dev website, where they were replaced by one screenshot. The
captions say what each screen's build state was on 21 December 2026.

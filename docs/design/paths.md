# Paths in the prompt

Type `@`, get a list of files that narrows as you type, pick one: the path is in the prompt and the file goes to the model with it. Partly built ([#1043](https://github.com/writfold-dev/writfold/issues/1043), [#1044](https://github.com/writfold-dev/writfold/issues/1044), [#1045](https://github.com/writfold-dev/writfold/issues/1045), [#1048](https://github.com/writfold-dev/writfold/issues/1048), [#1050](https://github.com/writfold-dev/writfold/issues/1050)): files are listed, picked and typed in full, read by the harness for their prompt, and refused by a rule like any read. A frame marked partly built shows more than is drawn today: lines of a file and paths outside the work tree come later. The decisions are in the [RFC](../rfcs/2026-12-23-paths-in-the-prompt.md), accepted on 23 December 2026; where this page and the RFC differ, the RFC holds. It is the sibling of the [command list](commands.md#list): the same place under the prompt, the same eight rows, the same keys.

![The main frames on one sheet](paths/onepage.svg)

**Keys**

| Key | In the file list | In the command list today |
|---|---|---|
| `↑` `↓`, `PgUp` `PgDn` | Move; the focus stays on its path when rows arrive | The same |
| `Enter` | Put the path in the prompt. It never sends; with no row to pick it sends, as if the list were not there | Run the row; with no row, run what is typed |
| `Tab` | On a file, the same as `Enter`. On a folder, go into it and keep the list open | Put the row in the prompt and run nothing |
| `Esc` | Close the list, keep the text. It does not stop a running turn; the next `Esc` does | Close the list, keep the text |
| a space | End the path and close the list. Inside `@"…"` it is a letter | |

The rule both lists share: `Tab` only writes in the prompt, `Enter` does what the row is for, and `Esc` loses nothing.

**From Claude Code, and not**

| Behaviour | Where it is from |
|---|---|
| `@` opens a menu of files, `Tab` completes the path, `Esc` closes it, `↑` `↓` move | Its documentation ([workflows](https://code.claude.com/docs/en/common-workflows#reference-files-and-directories), [key bindings](https://code.claude.com/docs/en/keybindings#autocomplete-actions)) |
| A file's content goes with the prompt, a folder gives its listing, several paths fit in one prompt, a path may be absolute | The same page |
| Files that `.gitignore` matches are left out of the list by default | Its [settings](https://code.claude.com/docs/en/settings-reference#respectgitignore) |
| A deny rule for reading holds for `@` too; for a file its reader refuses, the model gets only the path | Its [permissions](https://code.claude.com/docs/en/permissions#read-and-edit) and [Read tool](https://code.claude.com/docs/en/tools-reference#read-tool-behavior) |
| A match in the file name stands over a match across folders; lines can be named, as `@file#10-12`; a clicked folder is entered | Its changelog |
| `Enter` picks and does not send; quotes around a path with a space | Guessed: not found in those pages |
| What a bare `@` lists, the right cell, the tone of a picked path, the notes when nothing matches, the receipts, the box for a path outside | Ours |

Claude Code also adds the `CLAUDE.md` files of the folders above a file named with `@`. That is not proposed here.

**What the design rests on**

- A path is made by a pick: Enter or Tab on a row, or a name typed out in full. Typed in full means every letter came from a key with the list open, a space or sending ends the word, and it names exactly one file or folder inside the project. So `@src/config.rs` typed and followed by a space is attached, as in Claude Code. A name the listing has not reached is looked up by itself, and no key waits for that.
- Nothing else makes one. A pasted `@~/notes.md`, a recalled prompt, a name outside the project and a word the list was closed on with Esc are text, and no file is read for them. To make a pasted word a path, type a key in it: the list opens, and Enter picks.
- Each path is one call the harness makes when the prompt goes to the model: `read` for a file, `search` for a folder's names. The call is judged at `pre-tool`, recorded and given a receipt like any call of the model's, so a deny rule, a question and the ledger hold for it. Nothing reads a file beside that road.
- The reads of one prompt go one at a time, in the prompt's order. `read` gives the limits (2,000 lines or 256 KiB a file), and the search's walk gives the names (200,000 entries or 20 seconds).
- The names are walked once, away from the keys, and each letter narrows what is already held. No key waits for the disk.
- What was attached stands after the prompt in the conversation and is never rewritten, so the start of a request stays as it was.
- The words the model is told are the words in the transcript.

**Decided** (the RFC has the reasons)

| # | Question | Decided |
|---|---|---|
| 1 | Does the content go with the prompt, or only the path? | The content, as one `read` call the harness makes. Only the path when it is not text |
| 2 | How much may one prompt attach? | Eight paths and 256 KiB in all, each file as a `read` allows. The file that passes the total gives its first lines and says `partial`; a path after that gives its name only, and the row says so |
| 3 | When is a file read? | When the prompt goes to the model, so a queued one is not stale |
| 4 | Does `Enter` on a list ever send? | No |
| 5 | What does a bare `@` list? | Changed files, then files this session read or edited, then the top of the project |
| 6 | How are lines written? | `:10-40`, and `#10-40` is taken too |
| 7 | How is an ignored file reached? | By typing its folder or its whole name. No setting, no extra key |
| 8 | A path outside the project? | The box that already asks about a folder outside the work tree, with its answers. It starts on No. There is no way back to the editor from it: the prompt is already sent |
| 9 | A file that is gone or refused: is the prompt held back? | No. It is sent, and you and the model are both told |
| 10 | Which tone has a picked path? | The host tone, periwinkle. Its meaning in [palette.md](palette.md) widens to "what the harness did itself, or will do when the prompt is sent"; no tone is added |
| 11 | Pictures? | PNG goes inline to a model whose row says `images` ([pictures RFC](../rfcs/2026-12-26-pictures-as-content.md)); other image formats and non-image models get path only |
| 12 | `@` in mail to a child agent? | Not planned yet. The prompt to main only |
| 13 | In ASCII, how is a cut path written? | With `...` at its front. `…` is `~` there, and `~/src` would read as the home folder; this holds for every list that cuts a path |

Generated by [`render.py`](render.py) from [`src/paths.txt`](src/paths.txt); do not edit the SVGs.

| Screen | State |
|---|---|
| [Just typed @](#at) | planned |
| [Letters narrow it](#letters) | partly built |
| [A folder](#folder) | partly built |
| [Nothing matches, and an ignored file](#nomatch) | planned |
| [A very large repository](#listing) | planned |
| [In the prompt](#picked) | partly built |
| [An @ that is not a path, and Esc](#notpath) | partly built |
| [What the model was given](#sent) | partly built |
| [What could not go with it](#sentnot) | partly built |
| [A path outside the project](#outside) | planned |
| [While the agent works](#queued) | partly built |
| [At sixty columns](#at60) | partly built |
| [At eighty columns](#at80) | partly built |
| [At a hundred and twenty columns](#at120) | partly built |
| [A skill in a prompt](#named) | built |
| [Without colour, in ASCII](#ascii) | partly built |

<a id="at"></a>
## Just typed @

**Planned.** What stands in the list before any letter. Claude Code does not document what it lists here, so the order is ours.

First the files most likely meant: the ones changed in the work tree, then the ones this session read or edited, newest first. Then the top of the project, folders before files. The right cell says why a row is there. Enter only puts a path in the prompt, so Enter on a list nobody read sends nothing.

![Just typed @](paths/at.svg)

<a id="letters"></a>
## Letters narrow it

**Partly built.** Claude Code documents one ranking rule, followed here: a file whose name holds the letters stands over one that matches only across its folders.

The matched letters are in the accent tone. A path with no room loses its front, at a `/`, so the file name is always whole. Eight rows show, and the last row counts the rest. The words at the right stand after the paths of up to half the width, so one long path does not push them away. Letters also match in order and not only as one run, after the paths that hold the run.

![Letters narrow it](paths/letters.svg)

<a id="folder"></a>
## A folder

**Partly built.** Claude Code: Tab completes the path, and a folder that is clicked is entered. That Enter picks the folder itself is our guess at the same habit.

A folder ends in `/`. Tab goes into it and the list stays open on what it holds; Enter picks the folder itself. Once inside, a space ends the path, so `@src/net/` and a space is the folder too. Backspace over the `/` goes back out. The last line of the status box says what Tab does on the row in focus.

![A folder](paths/folder.svg)

<a id="nomatch"></a>
## Nothing matches, and an ignored file

**Planned.** Claude Code leaves out what `.gitignore` matches, by default. Reaching an ignored file by typing its folder is ours.

With no match there is no row to pick, so Enter sends what was typed, as it does under the command list. What Git ignores never stands among the matches; the note names what was left out, and does not look inside it. To reach one on purpose, type its folder with the `/`, or its whole name: the rows then say that Git ignores them.

![Nothing matches, and an ignored file](paths/nomatch.svg)

<a id="listing"></a>
## A very large repository

**Planned.** The limits are the ones of the harness's own search: 200,000 entries or 20 seconds. Claude Code documents no limit here.

The list opens at once with what is known; the folders nearest the top come first. While names still arrive the header says so, and rows that arrive do not move the focus: it stays on its path. When a limit ends the listing, the header says that too, and a typed folder is read directly, whatever the listing reached.

![A very large repository](paths/listing.svg)

<a id="picked"></a>
## In the prompt

**Partly built.** Several paths in one prompt, and lines of a file, are in Claude Code too; it writes the lines `#10-12`. We write `:10-40`, as compilers do, and take `#10-40` as well.

A picked path is text, in the tone of what the harness does itself, with a space after it. Every letter can be edited; editing it opens the list again. The status box counts the paths, so the tone is not the only sign. A path with a space gets quotes. A `:` typed after a pick takes that space back, and the note says how many lines there are.

![In the prompt](paths/picked.svg)

<a id="notpath"></a>
## An @ that is not a path, and Esc

**Partly built.** That Esc closes the menu and Tab accepts is Claude Code's documented binding. Where the list opens is our rule.

The list opens at the start of the prompt or after a space, a quote or an opening bracket, and never for pasted text. So an email address never opens it. A decorator does, finds nothing and is sent as typed; a space or Esc ends the list. Esc keeps the text and the list stays closed for that word: after it `@config` is not a path, even when a file has that name.

![An @ that is not a path, and Esc](paths/notpath.svg)

<a id="sent"></a>
## What the model was given

**Partly built.** Claude Code puts a file's content, and for a folder its listing, in the conversation. The same here, with a receipt for each.

The sent prompt keeps its words. Under it one host block says what went with it: the harness read these, the model did not have to ask. Each row is the receipt of the call the harness made, with the coverage first: a `read` for a file, a `search` for a folder, which gives the names in it and not what the files hold. Ctrl+O shows the text itself.

![What the model was given](paths/sent.svg)

<a id="sentnot"></a>
## What could not go with it

**Partly built.** Claude Code sends only the path of a file its reader refuses, and leaves out what a deny rule matches. Saying each case in the transcript is ours.

The prompt is always sent, and the model is told the same words as you. A file over the limit of a `read` (2,000 lines or 256 KiB) gives its first part. An image or a file that is not text gives its path. A file that has gone is red. A word that names no file, like `@types/node` here, is text: nothing is read and nothing is said. A name typed in full and sent before it could be looked up is sent as text, and the row says so. A rule's deny has the four parts every refusal has.

![What could not go with it](paths/sentnot.svg)

<a id="outside"></a>
## A path outside the project

**Planned.** Claude Code takes absolute paths too. Asking first is ours.

Typing `@~/`, `@/` or `@../` lists that folder; the names are for you and are not sent. When the prompt goes to the model, the box that asks about a folder outside the work tree asks before the file is read. It starts on No, and No leaves the path as text. The prompt is already sent by then, so no answer goes back to the editor. A folder you allowed for the session is not asked about again; one that holds a sign-in is asked about each time.

![A path outside the project](paths/outside.svg)

<a id="queued"></a>
## While the agent works

**Partly built.** Queued messages go out as they do today, and Claude Code queues them too. Reading the file late is our choice.

The list opens over a running turn as well. Its Esc closes the list and does not stop the turn; the next Esc does. A queued message stays dim, paths and all, and `↑` takes it back. Its files are read when it is sent, not when it is typed, so the model gets them as the turn left them.

![While the agent works](paths/queued.svg)

<a id="at60"></a>
## At sixty columns

**Partly built.** The same list, narrow. Drawn at 60 columns.

The right cell goes first, then the front of a path. The file name stays whole. No row wraps, and hints are dropped whole from the right.

![At sixty columns](paths/at60.svg)

<a id="at80"></a>
## At eighty columns

**Partly built.** The same list at the usual width. Drawn at 80 columns.

The right cell fits. The long path loses more of its front.

![At eighty columns](paths/at80.svg)

<a id="at120"></a>
## At a hundred and twenty columns

**Partly built.** The same list, wide. Drawn at 120 columns.

Every path is whole. The columns are not stretched to the edge.

![At a hundred and twenty columns](paths/at120.svg)

<a id="named"></a>
## A skill in a prompt

**Built.** A skill named with / anywhere in the text: [#1669](https://github.com/writfold-dev/writfold/issues/1669).

/ at the start of a word lists the skills, whose ID holds what follows. Enter or Tab puts the ID in the prompt, and the skill is loaded with it. A command acts only at the start, so here it is dimmed and cannot be picked. What acts has the harness's own colour, in the prompt and once sent.

![A skill in a prompt](paths/named.svg)

On a light terminal with the light table of tones:

![A skill in a prompt, on a light terminal with the light table](paths/named-paper.svg)

<a id="ascii"></a>
## Without colour, in ASCII

**Partly built.** With `NO_COLOR` and `WRITFOLD_ASCII=1`.

The matched letters are not marked: the narrowing itself shows them. The focus is `>`, a cut path starts with `...`, a folder ends in `/`, the right cell is a word, and the status box counts the paths. Nothing here is said by tone alone.

![Without colour, in ASCII](paths/ascii.svg)

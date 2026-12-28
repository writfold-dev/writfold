# Code in colour

Code is coloured in an edit's rows, in a fenced block with a language and in the box that
asks about a change ([#1457](https://github.com/writfold-dev/writfold/issues/1457)).

![A Rust edit, a Python edit and a fenced Rust block in colour](syntax/colours.png)

The picture is drawn from the highlighter's own spans in a browser, not from a terminal.

| Class | Dark | 16 colours | Light terminal |
|---|---|---|---|
| comment | `#6E7483`, on a red or green row `#8E94A3` | bright black | `#5C6370` |
| keyword, operator, tag | `#E37080` | magenta | `#B8224A` |
| function, attribute | `#6ED995` | green | `#165732` |
| parameter, `self` | `#D4A366` | yellow | `#9A5B14` |
| string | `#89C98E` | bright yellow | `#256E3E` |
| number, constant | `#B39BF0` | bright magenta | `#5D38BD` |
| type | `#6AC4D8` | cyan | `#186A7E` |
| the rest | the terminal's own; `#E5E7EC` on a dark diff fill | own | own; `#16181D` on a light diff fill |

- Colour changes no text, width, wrap, copy or journal byte: it is a pass over finished rows.
- A diff is coloured from the whole file, so a row inside a long comment is a comment.
- Rows are drawn plain until their colours are there, and stay plain where there are none:
  an unknown language or a text over 1 MiB.
- `NO_COLOR` draws none. In sixteen colours a diff keeps its red and green text and is not
  coloured, because there it has no other fill.

## How it reads

One small lexer of our own with a table for each language (`crates/writfold-syntax`): comments,
strings, numbers, keywords, and how a function, a type and a parameter are known. No grammar, no
C, no regular expression, no dependency. It colours what it is sure of: a quote that does not
close ends with its line, a quote right after a letter opens nothing, and what may or may not be a
regular expression stays plain. A parameter is known by where it stands, so some stay uncoloured
(a closure's in Rust, a method's without a type in JavaScript).

It was compared by hand with tree-sitter's grammars on tracked files of the repositories on the
author's machine: the share of all tokens that got the same class.

| Language | Files | Agree | Where they differ most |
|---|---|---|---|
| Rust | 80 | 97% | method calls inside macros are coloured here |
| Python | 60 | 99% | `self` outside a signature is coloured here |
| TypeScript | 60 | 98% | methods of an interface are functions here |
| JavaScript | 10 | 98% | |
| C | 6 | 94% | escapes, which this lexer marks and that one does not; some operators |
| Shell | 60 | 92% | `$(...)` inside a string stays in the string's colour |
| JSON | 40 | 99% | |
| TOML | 60 | 99% | |
| YAML | 50 | 90% | a key is coloured as a keyword here, on purpose |
| HTML | 7 | 90% | an attribute's quotes are string here |
| CSS | 3 | 93% | a hex colour is a number here; selectors' punctuation |
| Go | | not compared | |
| C++ | | not compared | |
| Java | | not compared | |

Go, C++ and Java are tested with short files written for them: generics, raw strings, text
blocks, runes and preprocessor lines. SQL, Lean and Markdown have no grammar to compare with.

## A light terminal

`[screen] theme = "light"` paints code from the light values above, including on its native light
diff tints (`#E4F4EB` / `#FCE6E9`)
([#1433](https://github.com/writfold-dev/writfold/issues/1433),
[#1900](https://github.com/writfold-dev/writfold/issues/1900)). In 256 colours, `function` takes
step `22` so it stays green rather than snapping to grey. With the dark theme, where `COLORFGBG`
says the ground is light, a fenced block stays in the terminal's own colour. The terminal is asked
nothing. `NO_COLOR` turns colours off.

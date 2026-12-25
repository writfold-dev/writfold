# Code in colour

Code is coloured in an edit's rows, in a fenced block with a language and in the box that
asks about a change ([#1457](https://github.com/writfold-dev/writfold/issues/1457)).

![A Rust edit, a Python edit and a fenced Rust block in colour](syntax/colours.png)

The picture is drawn from the highlighter's own spans in a browser, not from a terminal.

| Class | Dark | 16 colours | Light terminal (planned with the light table) |
|---|---|---|---|
| comment | `#75715E`, on a red or green row `#A59F85` | bright black | `#77736B` |
| keyword, operator, tag | `#F92672` | magenta | `#C4165C` |
| function, attribute | `#A6E22E` | green | `#4F7A10` |
| parameter, `self` | `#FD971F` | yellow | `#A05A00` |
| string | `#E6DB74` | bright yellow | `#7A6A00` |
| number, constant | `#BE84FF` | bright magenta | `#7A3FD0` |
| type | `#66D9EF` | cyan | `#1F7A8C` |
| the rest | the terminal's own; `#F8F8F2` on a red or green row | own | own |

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

There is no light table in code yet ([#1433](https://github.com/writfold-dev/writfold/issues/1433),
with [#1380](https://github.com/writfold-dev/writfold/issues/1380)). Where `COLORFGBG` says the
ground is light, a fenced block stays in the terminal's own colour, and a diff is coloured on its
dark red and green as anywhere. The terminal is asked nothing. On a light terminal that does not
say so, code blocks can be hard to read until then (yellow, green and cyan are under 2:1 on white);
`NO_COLOR` turns colours off. The light values above are for that table.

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
  an unknown language, a text over 1 MiB or nested past 512 brackets, a parse that is late.
- `NO_COLOR` draws none. In sixteen colours a diff keeps its red and green text and is not
  coloured, because there it has no other fill.
- SQL, Lean and Markdown are read by a small lexer: comments, strings and keywords, and for
  Markdown headings, code and link addresses.

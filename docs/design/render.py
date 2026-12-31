#!/usr/bin/env python3
"""Render the harness design frames in `src/*.txt` to SVG and the pages that embed them.

    python3 docs/design/render.py          # rewrite screens/, commands/, decisions/, history/ ... and their pages
    python3 docs/design/render.py --check  # exit 1 if a committed file differs from what this would write

Standard library only. A frame is rows of `tone text`; the tone letters are listed in `TONES`
below, and the colours are the dark theme of `palette.md` (the one the harness paints).
The text is monospace, one `<tspan>` per run of one colour, each placed at its cell, so
columns line up whichever monospace font the reader's browser falls back to.
"""
from html import escape as e
from html.parser import HTMLParser
from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parent
ISSUES = 'https://github.com/writfold-dev/writfold/issues/'

# The dark palette (see palette.md, Crisp Swiss Grid). Keys are the class names the row painter uses.
PAL = {
    'bg': '#131417', 'line': '#2A2D36', 'fg': '#E5E7EC', 'hi': '#F5F6F9',
    'dim': '#858B98', 'f': '#505562', 'ac': '#F05D3B', 'am': '#D4A366',
    'ok': '#4EC07A', 'err': '#F4586A', 'warn': '#EAB642', 'ho': '#7E9EF0',
    'add': '#C3F0D4', 'del': '#FFCFD5',
    'on': '#F5F6F9',  # text on a row with a fill
    'code': '#66C5DB', 'h1': '#5A392E', 'h2': '#9C4E38', 'h3': '#D96848',
}
# A light terminal (Cotton Paper canvas): ground and plain text come from the terminal.
LIGHT = {'bg': '#FAFAFB', 'line': '#D8DCE3', 'fg': '#16181D', 'hi': '#16181D'}
# The tones of the light table (palette.md, "A light terminal"; #1433, #1900): every word tone has
# >= 4.5:1 on white, paired with native Cotton Paper fills and tabs below.
PAPER = {
    'dim': '#5C6370', 'f': '#979EAB', 'ac': '#BD3212', 'am': '#925510',
    'ok': '#18713E', 'err': '#CA2036', 'warn': '#865A00', 'ho': '#3557C7',
    'add': '#134B2B', 'del': '#821525', 'on': '#16181D',
    'code': '#1A6D82', 'h1': '#E8C4B8', 'h2': '#DC8A72', 'h3': '#CE5432',
}
FILL = {'u': '#1B1D22', 'sel': '#23262E', 'add': '#163022', 'del': '#3D1C22', 'leaf': '#181A1F', 'leafsel': '#24272F'}
PAPER_FILL = {'u': '#EFF1F5', 'sel': '#E4E8F0', 'add': '#E4F4EB', 'del': '#FCE6E9', 'leaf': '#F3F5F8', 'leafsel': '#E6E9F0'}
# Tabs of the operator's box: a fill behind words, not behind a row, as (background, text, bold).
DARK = dict(PAL)  # tones on a row's fill (swapped to PAPER on native light-paper scenes)
TAB = {
    'here': ('#F05D3B', '#131417', True), 'danger': ('#F4586A', '#131417', True),
    'wait': ('#24272F', '#D5D8E0', False),
    'yes': ('#163022', '#C3F0D4', False), 'no': ('#3D1C22', '#FFCFD5', False),
    'leaf': ('#181A1F', '#F5F6F9', True), 'open': ('#EAB642', '#131417', True),
}
PAPER_TAB = {
    'here': ('#BD3212', '#FFFFFF', True), 'danger': ('#CA2036', '#FFFFFF', True),
    'wait': ('#E6E9F0', '#16181D', False),
    'yes': ('#DCF1E5', '#134B2B', False), 'no': ('#FCE6E9', '#821525', False),
    'leaf': ('#E6E9F0', '#16181D', True), 'open': ('#EAB642', '#16181D', True),
}
# The names of the approval modes, here only. A source writes `<<m3>>`, `<<m3^>>` in capitals and
# `<<m3,10>>` filled to ten cells, so a rename moves no column.
MODES = {'m1': 'CONFIRM', 'm2': 'AUTO', 'm3': 'FLOW', 'm4': 'OPEN'}
FONT = "ui-monospace, SFMono-Regular, Menlo, Consolas, 'DejaVu Sans Mono', 'Noto Sans Symbols 2', 'Segoe UI Symbol', monospace"
SHEET = '#0C0D10'  # the ground between the frames of a sheet
CW, LH, PAD, SIZE = 8.4, 22, 18, 14  # cell width, row height, frame padding, font size

# --- the row painter: tone letters to marked-up rows ------------------------------------------
WIDTH = 100
BASE = {'p': '', 'c': '', 'w': '', 'a': '', 'h': '', 'r': 'err', 'y': 'warn', 'd': 'dim', 'g': 'ok', 'q': 'am', '-': 'del', '+': 'add'}
MARK = {'c': 'ok', 'w': 'am', 'r': 'err', 'h': 'ho'}
# A word of a prompt that acts, written `{/review}` in a source.
ACTS = re.compile(r'\{([/@][^{}\s]+)\}')
GUTTER = re.compile(r'^\s*(?:(?:[⎿●◆✗❯▸·○?+*>x]|\|_|<>) )?')
CHILD = re.compile(r'^\w+ │ ')
HEAD = re.compile(r'^(●|◆|\*|<>) (\w+)(\([^)]*\))(.*)$')
AGENT = re.compile(r'^([▸❯]?)(\s*)([●○✓✗]) (\S+)(\s+)(.*?)(✉ .*)?$')
OPTION = re.compile(r'^([▸❯]| ) (\[?\d[\].](?: \[[x ]\])?) (.*?)(  +.*| · .*)?$')
TO = re.compile(r'❯ (To \S+(?: ✉)?) │ ?(.*)')
LIST = re.compile(r'^([▸❯]|-| ) (.*?)(  +.*)?$')
GLYPH = {'●': 'ok', '○': 'f', '✓': 'ok', '✗': 'err'}


def wrap(text, width):
    if len(text) <= width:
        return [text]
    indent = ' ' * GUTTER.match(text).end()
    rows, row, first = [], '', True
    for word in text.split(' '):
        if first:
            row, first = word, False
        elif row.strip() and len(row) + 1 + len(word) > width:
            rows.append(row)
            row = indent + word
        else:
            row += ' ' + word
    return rows + [row]


def i(cls, text):
    return f'<i class="{cls}">{e(text)}</i>' if cls else e(text)


def first_row(tone, row):
    pad, body = row[:len(row) - len(row.lstrip(' '))], row.lstrip(' ')
    base = BASE[tone]
    if tone in '-+':
        return base, e(body)
    if tone == 'a' and (m := AGENT.match(row)):
        focus, lead, glyph, name, gap, doing, mail = m.groups()
        who = f'<b>{e(name)}</b>' if glyph == '●' else i('am' if glyph == '○' else 'dim', name)
        head = f'{focus and i("ac", focus)}{lead}{i(GLYPH[glyph], glyph)} {who}{gap}{i("dim", doing)}{i("ac", mail) if mail else ""}'
        return ('sel' if focus else ''), head
    if body[:2] in ('⎿ ', '|_'):
        return base, f'{pad}{i("f", body[:2].strip())}{e(body[len(body[:2].strip()):])}'
    if tone in MARK and (m := HEAD.match(body)):
        glyph, name, args, rest = m.groups()
        return '', f'{pad}{i(MARK[tone], glyph)} <b>{name}</b>{e(args)}{i("dim", rest)}'
    if tone == 'c' and body[:2] in ('❯ ', '> '):
        return 'u', f'{i("dim", body[0])}{e(body[1:])}'
    if tone == 'p' and (m := TO.match(body)):
        return '', f'{i("ac", "❯")} {i("am", m[1])}{i("f", " │ ")}{e(m[2])}'
    if tone == 'p' and body[:2] in ('▸ ', '● ', '* ', '❯ ', '> '):
        words = ACTS.sub(lambda m: i('ac' if m[1].startswith('/') else 'ho', m[1]), e(body[1:]))
        return '', f'{pad}{i("ac", body[0])}{words}'
    return base, e(row)


def paint(tone, text, width):
    child = CHILD.match(text)
    if child:
        out = []
        for cls, row in paint(tone, text[child.end():], width - child.end()):
            out.append(('', i('f', child.group()) + (f'<span class="{cls}">{row}</span>' if cls else row)))
        return out
    lines = wrap(text, width)
    if any(len(row) > width for row in lines):
        raise SystemExit(f'a row that cannot wrap is over {width} cells: {text!r}')
    cls, head = first_row(tone, lines[0])
    return [(cls, head)] + [(cls, e(row)) for row in lines[1:]]


def status(tone, text, width):
    """A row of the frameless status line (`o` where, `s` what, `t` keys) in Direction C tones."""
    left, _, right = text.partition('{>}')
    fields = left.split(' · ')
    moved = 'policy moved' in left
    if tone == 'o':
        segs = [('', '  ')]
        for n, field in enumerate(f for f in fields if f):
            segs.append(('', '  ' if n else ''))
            warns = field in ('not a repository', 'your home folder, not a project')
            segs.append(('warn' if warns else 'fg' if n == 0 else 'dim', field))
    elif tone == 's':
        segs = [('', '  ')]
        for n, field in enumerate(fields):
            if n:
                segs.append(('', '  '))
            if n == 0:
                segs.append(('hi', field))
            elif field.startswith('ctx ') and field.endswith('%-'):
                segs.append(('', 'CTX ' + field[4:-1]))
            elif field.startswith('ctx ') and field.endswith('%'):
                segs += [('', 'CTX ' + field[4:] + ' '), ('meter:' + field[4:-1], ' ' * 8)]
            elif field.startswith('owes') or 'uncertain' in field or field.endswith('%'):
                segs.append(('warn', field))
            elif field == 'confirm':
                segs.append(('ho', 'CONFIRM'))
            elif field == 'auto':
                segs.append(('ok', 'AUTO'))
            else:
                segs.append(('', field))
    else:
        segs = [('', '  '), ('warn' if 'owed' in fields[0] else 'dim', fields[0])]
        if fields[1:]:
            segs.append(('dim', '   ' + '   '.join(fields[1:])))
    used = sum(len(t) for _, t in segs)
    if right:
        segs += [('', ' ' * max(2, width - used - len(right))), ('dim', right)]
    out, room = '', width
    for cls, t in segs:
        if len(t) > room:
            t = t[:room - 1] + '…'
        room -= len(t)
        out += e(t) if moved and not cls.startswith('meter') else i(cls, t)
        if not room:
            break
    return 'err' if moved else 'dim', out


def box(text, width=WIDTH):
    edge, body = text[:1], text[2:]
    if edge == '├':
        return '', i('f', '├─' + '─' * (width - 2))
    if len(body) + 3 > width:
        raise SystemExit(f'a box row is over {width} cells: {text!r}')
    if edge in ('┌', '╭'):
        title, _, right = body.partition('{>}')
        gap = ' ' * (width - 3 - len(title) - len(right))
        return '', f'{i("f", "┌─ ")}{i("warn" if title[:1] == "!" else "ac", title)}{gap}{i("dim", right)}'
    if edge in ('└', '╰'):
        return '', i('f', '└─ ') + i('dim', body)
    if m := OPTION.match(body):
        focus, number, label, says = m.groups()
        focused = focus in ('▸', '❯')
        row = f'{i("ac", "▸") if focused else " "} {i("dim", number)} {e(label)}{i("dim", says or "")}'
        return ('sel' if focused else ''), i('f', '│  ') + row
    if body[:2] == '$ ':
        return '', f'{i("f", "│  ")}{i("dim", "$")} <b>{e(body[2:])}</b>'
    return '', i('f', '│  ') + (i('dim', body) if body[:2] == '· ' else e(body))


def listrow(text, width):
    """A row of the list under the prompt: `▸` the focused one, `-` one that cannot be picked."""
    if len(text) > width:
        raise SystemExit(f'a list row is over {width} cells: {text!r}')
    mark, label, rest = LIST.match(text).groups()
    rest = rest or ''
    if mark == '-':
        return '', '  ' + i('dim', label + rest)
    focused = mark in ('▸', '❯')
    label = i('ac', label) if label[:1] == '/' else e(label)
    return ('sel' if focused else ''), f'{i("ac", "▸") if focused else " "} {label}{i("dim", rest)}'


CELLS = re.compile(r'([▰▪▁▃▅▇]+)|([▱▫]+)')


def meter(text, width):
    """A dim row that holds a meter or day cells: lit cells amber, idle cells faint."""
    if len(text) > width:
        raise SystemExit(f'a meter row is over {width} cells: {text!r}')
    out, at = '', 0
    for m in CELLS.finditer(text):
        out += e(text[at:m.start()]) + i('am' if m[1] else 'f', m[0])
        at = m.end()
    return 'dim', out + e(text[at:])


MARKS = re.compile(r'\*\*(.+?)\*\*|(`)')


def marked(text, width):
    """A row of the model's text after markdown (`k`): `**…**` is bold and its marks are gone, a
    backtick is faint, a row of `─` is faint, and a code row keeps its bytes behind a faint `│`
    (`┆` where a long row goes on)."""
    pad, body = text[:len(text) - len(text.lstrip(' '))], text.lstrip(' ')
    shown = len(text) if body[:2] in ('│ ', '┆ ') else len(text) - 4 * len(re.findall(r'\*\*.+?\*\*', body))
    if shown > width:
        raise SystemExit(f'a markdown row is over {width} cells: {text!r}')
    if body[:2] in ('│ ', '┆ '):
        return '', f'{pad}{i("f", body[0])}{e(body[1:])}'
    if body and not body.strip('─ '):
        return '', pad + i('f', body)
    head = ''
    if body[:2] in ('▸ ', '● '):
        head, body = i('ac', body[0]) + ' ', body[2:]
    out, at = '', 0
    for m in MARKS.finditer(body):
        out += e(body[at:m.start()]) + (f'<b>{e(m[1])}</b>' if m[1] else i('f', '`'))
        at = m.end()
    return '', pad + head + out + e(body[at:])


SPAN = re.compile(r'\{([a-z0-9]+):([^{}]*)\}')
FILLS = {'{band}': 'u', '{focus}': 'sel', '{leaf}': 'leaf', '{leaffocus}': 'leafsel'}


def marked_up(text, width):
    """A row written with its tones (`x`): `{tone:text}` paints a run (`dim`, `f`, `ac`, `am`, `ok`,
    `err`, `warn`, `ho`, `code`, `h1` to `h3`), `{b:text}` is bold, `{sub:text}` bold and dim, `{em:text}` slanted,
    `{rev:text}` reversed (a selection), `{here:…}`, `{wait:…}`, `{yes:…}`, `{no:…}`, `{leaf:…}` and `{open:…}` a tab
    with its fill; `{>}` sends the rest to the right edge; a row that starts
    with `{band}`, `{focus}`, `{leaf}` or `{leaffocus}` has that fill."""
    fill = next((cls for mark, cls in FILLS.items() if text.startswith(mark)), '')
    if fill:
        text = text[text.index('}') + 1:]
    left, mid, right = text.partition('{>}')
    shown = lambda part: len(SPAN.sub(lambda m: m[2], part))
    if mid:
        gap = width - shown(left) - shown(right)
        if gap < 1:
            raise SystemExit(f'a row is over {width} cells: {text!r}')
        text = left + ' ' * gap + right
    if shown(text) > width:
        raise SystemExit(f'a row is over {width} cells: {text!r}')

    def run(m):
        cls, body = m[1], m[2]
        if cls == 'b':
            return f'<b>{e(body)}</b>'
        if cls == 'sub':
            return f'<b>{i("dim", body)}</b>'
        if cls == 'em':
            return f'<em>{e(body)}</em>'
        return i(cls, body)
    out, at = '', 0
    for m in SPAN.finditer(text):
        out += e(text[at:m.start()]) + run(m)
        at = m.end()
    return fill, out + e(text[at:])


# A tone or fill mark. Only an `x` row reads them; one that any row would print is refused.
TONE_MARKS = 'b sub em rev here danger wait yes no leaf open dim f ac am ok err warn ho code h1 h2 h3'.split()
UNREAD = re.compile(r'\{(?:%s):|\{(?:band|focus|leaf|leaffocus)\}' % '|'.join(TONE_MARKS))


def unread(tone, text):
    """The mark `text` would print as it is written, if any."""
    if tone == 'x':
        text = text[text.index('}') + 1:] if any(text.startswith(m) for m in FILLS) else text
        text = SPAN.sub(lambda m: m[2] if m[1] in TONE_MARKS else m[0], text)
    found = UNREAD.search(text) or (tone == 'x' and SPAN.search(text))
    return found.group() if found else None


def rows(lines, width=WIDTH):
    """Marked-up rows of a frame: (row class, markup); a blank line is (None, '')."""
    out = []
    for line in lines:
        tone, text = line[:1], line[2:]
        if not line:
            out.append((None, ''))
            continue
        if mark := unread(tone, text):
            raise SystemExit(f'the mark {mark!r} is not read in the row {line!r}')
        if tone == '=':
            painted = [('hr', '')]
        elif tone == '~':
            painted = [('note', e(text))]
        elif tone in 'ost':
            painted = [status(tone, text, width)]
        elif tone == 'b':
            painted = [box(text, width)]
        elif tone == 'l':
            painted = [listrow(text, width)]
        elif tone == 'm':
            painted = [meter(text, width)]
        elif tone == 'k':
            painted = [marked(text, width)]
        elif tone == 'x':
            painted = [marked_up(text, width)]
        elif tone in BASE:
            painted = paint(tone, text, width)
        else:
            raise SystemExit(f'unknown tone in {line!r}')
        out += painted
    return out


# --- marked-up row to coloured runs ------------------------------------------------------------
class Runs(HTMLParser):
    def __init__(self, base, tones=None):
        super().__init__(convert_charrefs=True)
        self.tones = tones or PAL
        self.base, self.stack, self.runs = base, [], []
        self.heavy = PAL['on' if base == 'on' else 'hi']

    def handle_starttag(self, tag, attrs):
        self.stack.append((tag, dict(attrs).get('class', '')))

    def handle_endtag(self, tag):
        self.stack.pop()

    def handle_data(self, data):
        cls = next((c for t, c in reversed(self.stack) if t == 'i' and c), '')
        bold = any(t == 'b' for t, _ in self.stack)
        slant = any(t == 'em' for t, _ in self.stack)
        if cls.startswith('meter:'):
            lit = -(-int(cls[6:]) * 8 // 100)
            self.runs += [('▪' * lit, self.tones['am'], False), ('▫' * (8 - lit), self.tones['f'], False)]
            return
        if cls == 'rev':
            self.runs.append((data, PAL['bg'], bold, PAL['fg']))
            return
        if cls in TAB:
            ground, ink, heavy = TAB[cls]
            self.runs.append((data, ink, heavy, ground))
            return
        color = self.tones.get(cls) or (self.heavy if bold else PAL.get(self.base, PAL['fg']))
        self.runs.append((data, color, 'slant' if slant else bold))


def svg(lines, width=WIDTH, title=''):
    painted = rows(lines, width)
    w = round(width * CW + 2 * PAD)
    h = LH * len(painted) + 2 * PAD
    back, text = [], []
    for n, (cls, markup) in enumerate(painted):
        top = PAD + n * LH
        base = (cls or '').split()[0] if cls else ''
        if cls is None:
            continue
        if cls == 'hr':
            back.append(f'<path d="M{PAD} {top + LH / 2:.1f}h{width * CW:.0f}" stroke="{PAL["line"]}"/>')
            continue
        if cls == 'note':
            y = top + LH / 2
            body = re.sub(r'<[^>]+>', '', markup)
            from html import unescape
            body = unescape(body)
            end = PAD + (2 + len(body) + 1) * CW
            back.append(f'<path d="M{PAD} {y:.1f}h{2 * CW:.0f}M{end:.0f} {y:.1f}H{PAD + width * CW:.0f}" stroke="{PAL["line"]}"/>')
            text.append(f'<text x="{PAD + 3 * CW:.1f}" y="{top + 15}" fill="{PAL["dim"]}" font-style="italic">{e(body)}</text>')
            continue
        if base in FILL:
            if base in ('leaf', 'leafsel'):  # a panel: rows that meet, on the cells
                back.append(f'<rect x="{PAD}" y="{top}" width="{width * CW:.1f}" height="{LH}" fill="{FILL[base]}"/>')
        if base in FILL and base not in ('leaf', 'leafsel'):
            inset = 4 * CW if base in ('add', 'del') else 0
            back.append(f'<rect x="{PAD + inset - (0 if inset else 6):.1f}" y="{top}" width="{width * CW - inset + (0 if inset else 12):.1f}" height="{LH}" rx="{0 if inset else 4}" fill="{FILL[base]}"/>')
        parser = Runs('on' if base in ('u', 'sel', 'leafsel') else base if base in PAL else 'fg', DARK if base in FILL else None)
        parser.feed(markup)
        x = PAD + (4 * CW if base in ('add', 'del') else 0)
        spans, col = [], 0
        for data, color, bold, *behind in parser.runs:
            if behind:
                inset = 1 if behind[0] == PAL['fg'] else 0  # a tab fills its cells, a selection leaves a hair
                back.append(f'<rect x="{x + col * CW:.1f}" y="{top + inset}" width="{len(data) * CW:.1f}" height="{LH - 2 * inset}" fill="{behind[0]}"/>')
            for n, sign in enumerate(data):  # few fonts have this sign, so it is drawn
                if sign == '⎿':
                    text.append(f'<path d="M{x + (col + n + .4) * CW:.1f} {top + 2}v11h{CW * .6:.1f}" fill="none" stroke="{color}" stroke-width="1.3"/>')
            data = data.replace('⎿', ' ')
            if data.strip():
                weight = ' font-style="italic"' if bold == 'slant' else ' font-weight="700"' if bold else ''
                spans.append(f'<tspan x="{x + col * CW:.1f}" fill="{color}"{weight}>{e(data)}</tspan>')
            col += len(data)
        if spans:
            text.append(f'<text y="{top + 15}" xml:space="preserve">{"".join(spans)}</text>')
    label = e(title or 'A frame of the Writfold harness')
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" role="img" aria-label="{label}">\n'
            f'<title>{label}</title>\n'
            f'<rect width="{w}" height="{h}" rx="10" fill="{PAL["bg"]}"/>\n'
            f'<g font-family="{FONT}" font-size="{SIZE}" fill="{PAL["fg"]}">\n'
            + '\n'.join(back + text) + '\n</g>\n</svg>\n')


def light(lines, width, title, tones=None):
    """The same frame as a light terminal shows it; with `tones`, in the light Cotton Paper table."""
    dark_pal, dark_fill, dark_tab, dark_on = dict(PAL), dict(FILL), dict(TAB), dict(DARK)
    PAL.update(LIGHT)
    if tones:
        PAL.update(tones)
        FILL.update(PAPER_FILL)
        TAB.update(PAPER_TAB)
        DARK.update(PAL)
    try:
        return svg(lines, width, title)
    finally:
        PAL.update(dark_pal)
        FILL.update(dark_fill)
        TAB.update(dark_tab)
        DARK.update(dark_on)


def overview(source, scenes):
    """`src/NAME.overview.txt` as one picture: a title and an introduction, then `## Heading`, a
    sentence and rows of frames by id (`@ mode120 mode80`, `@ mode120:light`, `@ mode120:paper` in the light table), side by side."""
    top, *parts_ = read(source).split('\n## ')
    title, says = [line for line in top.split('\n') if line][:2]
    title, scenes = title.removeprefix('# '), {s['id']: s for s in scenes}
    gap, y, wide, parts = 40, 132, 0, []
    label = lambda x, y, size, tone, text, bold='': f'<text x="{x}" y="{y}" font-family="{FONT}" font-size="{size}"{bold} fill="{PAL[tone]}">{e(text)}</text>'
    heavy = ' font-weight="700"'
    for n, part in enumerate(parts_, 1):
        head, lede, *lines = [line for line in part.split('\n') if line]
        side = gap + 20 + 18 * len(str(n))
        parts += [label(gap, y + 26, 30, 'ac', str(n), heavy), label(side, y + 14, 19, 'hi', head, heavy), label(side, y + 38, 15, 'dim', lede)]
        y += 58
        for line in lines:
            x, tall = gap, 0
            for name in line.removeprefix('@ ').split():
                id_, _, ground = name.partition(':')
                s = scenes[id_]
                draw = {'': svg, 'light': light, 'paper': lambda *a: light(*a, PAPER)}[ground]
                frame = draw(s['rows'], s['width'], s['title']).rstrip('\n')
                w, h = map(int, re.search(r'width="(\d+)" height="(\d+)"', frame).groups())
                parts.append(label(x, y + 14, 13, 'dim', f'{s["title"]} · {s["width"]} columns'))
                parts.append(frame.replace('<svg ', f'<svg x="{x}" y="{y + 24}" ', 1))
                x, tall = x + w + gap, max(tall, h)
            wide, y = max(wide, x), y + 24 + tall + 28
        y += 26
    parts = [label(gap, 62, 28, 'hi', title, heavy), label(gap, 94, 16, 'dim', says)] + parts
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{wide}" height="{y}" viewBox="0 0 {wide} {y}" role="img" aria-label="{e(title)}">\n'
            f'<title>{e(title)}</title>\n<rect width="{wide}" height="{y}" fill="{SHEET}"/>\n' + '\n'.join(parts) + '\n</svg>\n')


def sheet(scenes, title, columns=2):
    """One picture of several frames, each under its title, filled into the shortest column."""
    gap, head, side = 28, 34, round(WIDTH * CW + 2 * PAD)
    tall, parts = [gap] * columns, []
    for s in scenes:
        n = tall.index(min(tall))
        x, y = gap + n * (side + gap), tall[n]
        frame = svg(s['rows'], s['width'], s['title']).rstrip('\n')
        h = int(re.search(r'height="(\d+)"', frame)[1])
        parts.append(f'<text x="{x}" y="{y + 20}" font-family="{FONT}" font-size="16" font-weight="700" fill="{PAL["hi"]}">{e(s["title"])}</text>')
        parts.append(frame.replace('<svg ', f'<svg x="{x}" y="{y + head}" ', 1))
        tall[n] = y + head + h + gap
    w, h = gap + columns * (side + gap), max(tall)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}" role="img" aria-label="{e(title)}">\n'
            f'<title>{e(title)}</title>\n<rect width="{w}" height="{h}" fill="{SHEET}"/>\n' + '\n'.join(parts) + '\n</svg>\n')


def story(source, columns=2):
    """`src/NAME.story.txt` as one picture: numbered moments in reading order, each with its sentence.
    A title and an introduction, then scenes as `parse_screens` reads them."""
    top = [line for line in source.read_text().split('\n## ')[0].split('\n') if line]
    title, says, scenes = top[0].removeprefix('# '), top[1], parse_screens(source)
    side = round(max(s['width'] for s in scenes) * CW + 2 * PAD)
    gap, head, y = 40, 62, 128
    label = lambda x, y, size, tone, text, bold='': f'<text x="{x}" y="{y}" font-family="{FONT}" font-size="{size}"{bold} fill="{PAL[tone]}">{e(text)}</text>'
    heavy = ' font-weight="700"'
    parts = [label(gap, 58, 28, 'hi', title, heavy), label(gap, 88, 16, 'dim', says)]
    for at in range(0, len(scenes), columns):
        tall = 0
        for n, s in enumerate(scenes[at:at + columns]):
            x = gap + n * (side + gap)
            frame = svg(s['rows'], s['width'], s['title']).rstrip('\n')
            tall = max(tall, int(re.search(r'height="(\d+)"', frame)[1]))
            parts.append(label(x, y + 24, 30, 'ac', str(at + n + 1), heavy))
            parts.append(label(x + 34, y + 14, 17, 'hi', s['title'], heavy))
            parts.append(label(x + 34, y + 38, 14, 'dim', s['lede']))
            parts.append(frame.replace('<svg ', f'<svg x="{x}" y="{y + head - 8}" ', 1))
        y += head + tall + gap
    w = gap + columns * (side + gap)
    return (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{y}" viewBox="0 0 {w} {y}" role="img" aria-label="{e(title)}">\n'
            f'<title>{e(title)}</title>\n<rect width="{w}" height="{y}" fill="{SHEET}"/>\n' + '\n'.join(parts) + '\n</svg>\n')


# --- sources ----------------------------------------------------------------------------------
def read(path):
    """A source with the names of the modes in place."""
    name = lambda m: (MODES[m[1]].upper() if m[2] else MODES[m[1]]).ljust(int(m[3] or 0))
    return re.sub(r'<<(m\d)(\^?)(?:,(\d+))?>>', name, path.read_text())


def linked(text):
    return re.sub(r'(?<![\w`])#(\d+)', lambda m: f'[#{m[1]}]({ISSUES}{m[1]})', text)


def parse_screens(path):
    """Scenes: `## id | Title | state | caption [| COLUMNS] [| shot] [| sheet] [| light] [| paper]`, a lede line, then rows."""
    out = []
    for block in re.split(r'^## ', read(path), flags=re.M)[1:]:
        head, *body = block.split('\n')
        id_, title, state, caption, *flags = [f.strip() for f in head.split('|')]
        rows_ = body[1:]
        while rows_ and not rows_[-1]:
            rows_.pop()
        out.append(dict(id=id_, title=title, state=state, caption=caption, lede=body[0], rows=rows_,
                        width=next((int(f) for f in flags if f.isdigit()), WIDTH), shot='shot' in flags,
                        sheet='sheet' in flags, light='light' in flags, paper='paper' in flags))
    return out


def parse_decisions(path):
    """Scenes with frames: `## id | Title | state | caption`, then `@@ window | state`, `> caption`, rows."""
    out = []
    for block in re.split(r'^## ', path.read_text(), flags=re.M)[1:]:
        head, *body = block.split('\n')
        id_, title, state, caption = [f.strip() for f in head.split('|')]
        frames = []
        for chunk in re.split(r'^@@ ', '\n'.join(body), flags=re.M)[1:]:
            _, *lines = chunk.split('\n')
            says = [l[2:] for l in lines if l.startswith('> ')]
            rows_ = [l for l in lines if not l.startswith('> ')]
            while rows_ and not rows_[-1]:
                rows_.pop()
            frames.append(dict(says=' '.join(says), rows=rows_))
        out.append(dict(id=id_, title=title, state=state, caption=caption, frames=frames))
    return out


def parse_history(path):
    """Three layouts (`## id | name | kind`, a line each), then stages (`@@ Stage [| caption]`)
    with variants A, B, C (`## A [| caption]`), `## Shared` rows added to each, `## Same as X`."""
    text = re.sub(r'^>( |$)', lambda m: 'p ❯' + (' ' if m[1] else ''), path.read_text(), flags=re.M)
    top, _, rest = text.partition('\n@@ ')
    layouts = []
    for block in re.split(r'^## ', top, flags=re.M)[1:]:
        head, *body = block.strip('\n').split('\n')
        id_, name, kind = [f.strip() for f in head.split('|')]
        layouts.append(dict(id=id_, name=name, kind=kind, says=body[0]))
    stages = []
    for chunk in ('@@ ' + rest).split('\n@@ ')[0:]:
        chunk = chunk.removeprefix('@@ ')
        head, *lines = chunk.split('\n')
        name, _, says = [p.strip() for p in head.partition('|')]
        variants, shared, same, cur = {}, [], None, None
        for part in re.split(r'^## ', '\n'.join(lines), flags=re.M)[1:]:
            h, *r = part.split('\n')
            key, _, vsays = [p.strip() for p in h.partition('|')]
            while r and not r[-1]:
                r.pop()
            if key == 'Shared':
                shared = r
            elif key.startswith('Same as'):
                same = key[8:]
            else:
                variants[key] = dict(says=vsays, rows=r)
        if same:  # "Same as X": the shared rows (the prompt and status box) are stage X's
            shared = next(t['shared'] for t in stages if t['name'] == same)
        stages.append(dict(name=name, says=says, variants=variants, shared=shared))
    return layouts, stages


# --- outputs ----------------------------------------------------------------------------------
# Pages whose source starts with `# Title`, a blank line and an introduction, before its first scene.
PAGES = [name for name in ('agents', 'status', 'usage', 'start', 'select', 'sticky', 'login', 'approval', 'paths', 'install', 'modes', 'effort', 'statusline', 'pastes', 'waiting', 'show-plan', 'goal', 'picture-input') if (HERE / f'src/{name}.txt').exists()]
STATE = {'built': 'built', 'partial': 'partly built', 'planned': 'planned'}


PAGES += [name for name in ('providers',) if (HERE / f'src/{name}.txt').exists()]


def write(files, path, text):
    files[path] = text


def build():
    files = {}
    # screens
    scenes = parse_screens(HERE / 'src/screens.txt')
    page = ['# The 31 screens', '',
            'Every screen of the harness as designed in the [final-design RFC](../rfcs/2026-12-18-harness-final-design.md), '
            'drawn at 100 columns (one at 60, one without colour). The state is how much of the screen the harness paints today; '
            'where something is not built the caption links the open issue. Generated by [`render.py`](render.py) from [`src/screens.txt`](src/screens.txt); do not edit the SVGs.', '',
            '| Screen | State |', '|---|---|']
    for n, s in enumerate(scenes, 1):
        page.append(f'| {n:02d} [{s["title"]}](#{s["id"]}) | {STATE[s["state"]]} |')
    page.append('')
    for n, s in enumerate(scenes, 1):
        write(files, f'screens/{s["id"]}.svg', svg(s['rows'], s['width'], f'{s["title"]}: {s["lede"]}'))
        note = s['caption']
        page += [f'<a id="{s["id"]}"></a>', f'## {n:02d}. {s["title"]}', '',
                 f'**{STATE[s["state"]].capitalize()}.** {linked(note)}{f" Drawn at {s['width']} columns." if s["width"] != WIDTH else ""}', '', s['lede'], '',
                 f'![{s["title"]}](screens/{s["id"]}.svg)', '']
    write(files, 'screens.md', '\n'.join(page))
    # the daily commands
    scenes = parse_screens(HERE / 'src/commands.txt')
    page = ['# The daily commands', '',
            'The commands of the composer and the screens they add, as planned in the [daily commands](../rfcs/2026-12-22-daily-commands.md), '
            '[sessions](../rfcs/2026-12-22-sessions-in-daily-use.md), [commit](../rfcs/2026-12-22-commit-from-the-session.md) and '
            '[project instructions](../rfcs/2026-12-22-project-instructions.md) RFCs, and the one that follows them: '
            '[reports about the tool](../rfcs/2026-12-22-agent-reports.md). `/usage` as a screen is on [its own page](usage.md). '
            'The last four frames are an answer with [markdown](../rfcs/2026-12-22-markdown-in-the-transcript.md). '
            'Every command that lists something uses one list under the prompt. '
            'Each caption links the issue that builds the screen. Generated by [`render.py`](render.py) from [`src/commands.txt`](src/commands.txt); do not edit the SVGs.', '',
            '| Screen | State |', '|---|---|']
    for s in scenes:
        page.append(f'| [{s["title"]}](#{s["id"]}) | {STATE[s["state"]]} |')
    page.append('')
    for s in scenes:
        write(files, f'commands/{s["id"]}.svg', svg(s['rows'], s['width'], f'{s["title"]}: {s["lede"]}'))
        page += [f'<a id="{s["id"]}"></a>', f'## {s["title"]}', '',
                 f'**{STATE[s["state"]].capitalize()}.** {linked(s["caption"])}{f" Drawn at {s['width']} columns." if s["width"] != WIDTH else ""}', '', s['lede'], '',
                 f'![{s["title"]}](commands/{s["id"]}.svg)', '']
    write(files, 'commands.md', '\n'.join(page))
    # the pages that carry their own title and introduction
    for name in PAGES:
        source = HERE / f'src/{name}.txt'
        head = read(source).split('\n## ')[0].strip('\n').split('\n')
        page = [head[0], ''] + [linked(line) for line in head[2:]] + ['',
                f'Generated by [`render.py`](render.py) from [`src/{name}.txt`](src/{name}.txt); do not edit the SVGs.', '',
                '| Screen | State |', '|---|---|']
        scenes = parse_screens(source)
        for s in scenes:
            page.append(f'| [{s["title"]}](#{s["id"]}) | {STATE[s["state"]]} |')
        page.append('')
        for s in scenes:
            write(files, f'{name}/{s["id"]}.svg', svg(s['rows'], s['width'], f'{s["title"]}: {s["lede"]}'))
            page += [f'<a id="{s["id"]}"></a>', f'## {s["title"]}', '',
                     f'**{STATE[s["state"]].capitalize()}.** {linked(s["caption"])}{f" Drawn at {s['width']} columns." if s["width"] != WIDTH else ""}', '', s['lede'], '',
                     f'![{s["title"]}]({name}/{s["id"]}.svg)', '']
            if s['light']:
                write(files, f'{name}/{s["id"]}-light.svg', light(s['rows'], s['width'], f'{s["title"]}, on a light terminal'))
                page += ['On a light terminal:', '', f'![{s["title"]}, on a light terminal]({name}/{s["id"]}-light.svg)', '']
            if s['paper']:
                write(files, f'{name}/{s["id"]}-paper.svg', light(s['rows'], s['width'], f'{s["title"]}, on a light terminal with the light table', PAPER))
                page += ['On a light terminal with the light table of tones:', '', f'![{s["title"]}, on a light terminal with the light table]({name}/{s["id"]}-paper.svg)', '']
        if (whole := HERE / f'src/{name}.overview.txt').exists():
            write(files, f'{name}/overview.svg', overview(whole, scenes))
        if (whole := HERE / f'src/{name}.onepage.txt').exists():  # the same, for a page that calls it so
            write(files, f'{name}/onepage.svg', overview(whole, scenes))
        if (moments := HERE / f'src/{name}.story.txt').exists():
            write(files, f'{name}/story.svg', story(moments))
        chosen = [s for s in scenes if s['sheet']]
        if chosen:
            write(files, f'{name}/onepage.svg', sheet(chosen, f'{head[0].removeprefix("# ")}: the main frames'))
        write(files, f'{name}.md', '\n'.join(page))
    # decisions
    page = ['# The operator\'s boxes', '',
            'The boxes that take the prompt\'s place when the harness needs the operator: a question, a permission, the tool roots, auto mode and a child\'s request. '
            'The rules are in the [operator decisions RFC](../rfcs/2026-12-18-operator-decisions.md); every permission box starts on No, and a rule\'s deny is never a box. '
            'None of these is built yet. Generated by [`render.py`](render.py) from [`src/decisions.txt`](src/decisions.txt).', '']
    for s in parse_decisions(HERE / 'src/decisions.txt'):
        page += [f'## {s["title"]}', '', f'**{STATE[s["state"]].capitalize()}.** {linked(s["caption"])}', '']
        for n, f in enumerate(s['frames'], 1):
            name = f'decisions/{s["id"]}-{n}.svg'
            write(files, name, svg(f['rows'], WIDTH, f'{s["title"]}: {f["says"]}'))
            page += [f['says'], '', f'![{s["title"]}, {n} of {len(s["frames"])}]({name})', '']
    write(files, 'decisions.md', '\n'.join(page))
    # history
    layouts, stages = parse_history(HERE / 'src/history.txt')
    page = ['# Rejected layouts', '',
            'Before the final design the harness was drawn three ways. They are kept as history: the reasons for the choice are in the '
            '[final-design RFC](../rfcs/2026-12-18-harness-final-design.md) (its summary and "Alternatives"). '
            'The decision took the presentation of Workshop and the way of opening an agent from Ledger. '
            'Generated by [`render.py`](render.py) from [`src/history.txt`](src/history.txt).', '']
    for l, key in zip(layouts, 'ABC'):
        page.append(f'- **{key}, {l["name"]}** ({l["kind"]}): {l["says"]}')
    page.append('')
    for st in stages:
        page += [f'## {st["name"]}', ''] + ([st['says'], ''] if st['says'] else [])
        for (key, v), l in zip(st['variants'].items(), layouts):
            name = f'history/{st["name"].lower()}-{key.lower()}.svg'
            write(files, name, svg(v['rows'] + st['shared'], WIDTH, f'{l["name"]}, {st["name"]}'))
            page += [f'**{key}, {l["name"]}.** {v["says"]}'.rstrip(), '', f'![{l["name"]}, {st["name"]}]({name})', '']
    write(files, 'history.md', '\n'.join(page))
    return files


def main():
    files = build()
    if '--check' in sys.argv:
        stale = [p for p, t in files.items() if not (HERE / p).exists() or (HERE / p).read_text() != t]
        print('\n'.join(f'differs: {p}' for p in stale) or 'rendered files are current')
        return 1 if stale else 0
    for p, t in files.items():
        (HERE / p).parent.mkdir(exist_ok=True)
        (HERE / p).write_text(t)
    print(f'wrote {len(files)} files')
    return 0


if __name__ == '__main__':
    sys.exit(main())

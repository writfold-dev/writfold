# Render a page, an SVG or a PDF page in the sandbox, then look at it

Work on a web page, an SVG mock or a document often ends with a visual check.
In Writfold, that loop uses two tools that already exist and starts no process
that outlives its command: `run` renders a PNG inside the sandbox, and `read`
looks at the PNG.

**A look itself cannot be required or gated:** a picture's coverage is
`unknown`, which meets no `saw:` requirement (`unknown_never_saw`) and is never
gate evidence, so any check that must hold is a command with an exit code run
as a gate with a receipt.

## Picture limits

Every PNG handed to `read` must fit all three bounds:

- file size: at most `1 MiB` (`1,048,576` bytes);
- each side: at most `4,096` pixels;
- total area: at most `8,847,360` pixels (for example `3,840×2,304` or `2,974×2,974`).

A PNG past any bound is refused at `read` before its bytes are stored; render
at a smaller viewport or scale it down first.

## Four measurements in the sandbox

Measured on Linux/WSL x86_64 with `bwrap 0.11.1`, `chrome-headless-shell`
(`Google Chrome for Testing 159.0.8154.6` under `~/.cache/ms-playwright`),
`/usr/bin/python3` (`3.14.4`), system `librsvg-2.so.2` (`2.61.3`) and
`libcairo.so.2` (`1.18.4`), `typst 0.15.1`, `ffmpeg 9.1`, and user Python
`3.13.18` with `Pillow 13.0.0`. `poppler-utils` (`pdftoppm`, `pdftotext`),
`mupdf-tools` (`mutool`), `ghostscript` (`gs`), `librsvg2-bin` (`rsvg-convert`),
`resvg` and `inkscape` were not installed on this host.

### 1. Where a contained command may write a picture

Inside a contained `run` command, `HOME` is set to `/tmp`, the host home folder
is hidden behind an empty `tmpfs`, and `/tmp` is a private per-command `tmpfs`
discarded on exit. A screenshot written to `/tmp/page.png` or `$HOME/page.png`
succeeds while the command runs, then vanishes before the next `read`:

```sh
# Inside command 1 (contained, write = true):
echo "HOME=$HOME"                                         # HOME=/tmp
printf '\211PNG\r\n\032\n' > /tmp/in-tmp.png
printf '\211PNG\r\n\032\n' > "$HOME/in-home.png"
mkdir -p .tmp/looks && printf '\211PNG\r\n\032\n' > .tmp/looks/in-tree.png
```

Observed immediately afterwards in command 2 and on the host:

| Path written in command 1 | Seen in command 2 / `read` | Effect on Git |
|---|---|---|
| `/tmp/in-tmp.png` | missing (`tmpfs` discarded on exit) | none |
| `$HOME/in-home.png` | missing (`HOME=/tmp`) | none |
| `.tmp/looks/in-tree.png` (`write = false`) | refused (`Read-only file system`, exit 2) | none |
| `.tmp/looks/in-tree.png` (`write = true`, `.tmp/` in `.gitignore`) | **found and readable** | `git status --short` empty |

Write rendered PNGs under a `.gitignore`d directory inside the work tree (such
as `.tmp/looks/` or `target/looks/`), with `"write": true` on the rendering
`run` call. Because Git ignores it, rendered pictures are neither committed nor
included in a gate's Git-tracked subject, and `run`'s tracked tree walk skips
them. Do **not** write `--screenshot=/tmp/page.png` when a later `read` needs
to look at the file.

### 2. Background server vs one-command loopback without network

Every contained command without `"network": true` runs under `--unshare-all` in
its own private network namespace with its own isolated `127.0.0.1` loopback.

1. Command A started `/usr/bin/python3 -m http.server 18731 --bind 127.0.0.1 --directory _site`
   in a contained sandbox with `network = false` (matching a contained
   background task without network).
2. Command B (a second contained `run` with `network = false`) requested
   `http://127.0.0.1:18731/` and failed immediately with
   `URLError: [Errno 111] Connection refused`.
3. A host probe outside the sandbox also failed with
   `URLError: [Errno 111] Connection refused`.
4. A single contained `run` (`network = false`) that started the server on
   `127.0.0.1:18731`, fetched `http://127.0.0.1:18731/`, and stopped the server
   succeeded (`HTTP 200`, `801` bytes, `86 ms`).

Without granting `"network": true` to both the background task and the renderer
(which opens the host network), the **one-command loopback pattern stays the
only contained form**.

### 3. Converting a page, an SVG and a PDF page: what each needs shown

- **Local web page (`chrome-headless-shell` + `/usr/bin/python3`):** show
  `~/.cache/ms-playwright` read-only (`[run] tools` or `"read"`). `/usr/bin/python3`
  is already in `/usr/bin`. Pass `--no-sandbox` (Writfold's system-call filter
  denies `clone(CLONE_NEWUSER)` and `unshare`, which Chromium's own sandbox
  requires). Needs `"write": true` for `.tmp/looks/` and no `"network": true`.
- **SVG to PNG:**
  - System `librsvg-2.so.2` + `libcairo.so.2` via `/usr/bin/python3`: **zero
    extra folders shown** (both live under `/usr/lib/x86_64-linux-gnu/`).
  - `/usr/bin/rsvg-convert` (from `librsvg2-bin`, when installed): **zero extra
    folders shown**.
  - `chrome-headless-shell` on `file://$PWD/…svg`: reuses
    `~/.cache/ms-playwright` read-only.
- **PDF page to PNG and text:**
  - Playwright's `chrome-headless-shell` (`159.0.8154.6`) **cannot render PDFs**:
    on `file://…/doc.pdf` it failed in `394 ms` with
    `Page load failed: net::ERR_ABORTED` (exit `1`, no file written), and over
    `http://127.0.0.1` it logged the same `net::ERR_ABORTED` while exiting `0`
    with no file written.
  - For arbitrary existing PDFs, install `poppler-utils` (`pdftoppm` and
    `pdftotext`) or `mupdf-tools` (`mutool`) under `/usr/bin` (**zero extra
    folders shown**) or under a declared tool root.
  - For documents authored in Typst (`.typ`), `typst compile --format png`
    renders a page directly once its install prefix is shown read-only.
- **Resizing an oversized PNG:**
  - System `libcairo.so.2` via `/usr/bin/python3` needs **zero extra folders
    shown**.
  - A user-installed Python package such as Pillow lives in
    `~/.local/lib/python3.13/site-packages`, which `HOME=/tmp` hides inside the
    sandbox even when the Python binary's own prefix is shown; both folders and
    `PYTHONPATH` must be passed.
  - Clamping only pixel dimensions is not enough: `ffmpeg -vf
    "scale=-2:'min(4096,ih)'"` on a tall `2,444×13,024` diagram produced
    `768×4,096` (`3,145,728` pixels) at **`1.41 MiB`** (`1,482,272` bytes),
    still past the `1 MiB` byte limit. A fit script must also check the output
    byte size and scale down until it is at most `1,048,576` bytes.

### 4. Measured times, pixel sizes and file sizes

Medians of three contained runs on the host above:

| Target and renderer | Extra folders shown | Output size | File size | Median time | Fits limits |
|---|---|---|---|---|---|
| Web page `_site/index.html`, `chrome-headless-shell` (mobile) | `~/.cache/ms-playwright` | `390×844` (`329,160` px) | `22.3 KiB` (`22,837` bytes) | `406 ms` | yes |
| Web page `_site/index.html`, `chrome-headless-shell` (desktop) | `~/.cache/ms-playwright` | `1,280×800` (`1,024,000` px) | `24.5 KiB` (`25,085` bytes) | `361 ms` | yes |
| Web page `_site/index.html`, `chrome-headless-shell` (wide) | `~/.cache/ms-playwright` | `1,920×1,080` (`2,073,600` px) | `28.1 KiB` (`28,759` bytes) | `292 ms` | yes |
| SVG `docs/design/picture-input/overview.svg`, `librsvg2` + `libcairo2` | none | `2,158×2,584` (`5,576,272` px) | `859.5 KiB` (`880,147` bytes) | `296 ms` | yes |
| SVG `docs/design/picture-input/overview.svg`, `chrome-headless-shell` | `~/.cache/ms-playwright` | `1,280×800` (`1,024,000` px) | `146.2 KiB` (`149,705` bytes) | `537 ms` | yes |
| SVG `docs/design/statusline/overview.svg`, intrinsic size (`librsvg2`) | none | `2,444×13,024` (`31,830,656` px) | `4.14 MiB` (`4,339,648` bytes) | `1,494 ms` | **no** |
| SVG `docs/design/statusline/overview.svg`, fit on render (`librsvg2`) | none | `614×3,276` (`2,011,464` px) | `776.4 KiB` (`795,069` bytes) | `1,272 ms` | yes |
| Oversized PNG (`4.14 MiB`) resized with `libcairo2` | none | `614×3,276` (`2,011,464` px) | `808.2 KiB` (`827,579` bytes) | `979 ms` | yes |
| Oversized PNG (`4.14 MiB`) clamped to `4,096` px height (`ffmpeg`) | `ffmpeg` prefix | `768×4,096` (`3,145,728` px) | `1.41 MiB` (`1,482,272` bytes) | `1,016 ms` | **no** (`> 1 MiB`) |
| Oversized PNG (`4.14 MiB`) resized with Pillow | Python + `site-packages` | `491×2,621` (`1,286,911` px) | `730.4 KiB` (`747,955` bytes) | `3,508 ms` | yes |
| A4 1-page Typst doc -> PNG page 1 at `144` ppi (`typst`) | `typst` prefix | `1,191×1,684` (`2,005,644` px) | `59.3 KiB` (`60,681` bytes) | `128 ms` | yes |
| A4 1-page Typst doc -> PNG page 1 at `200` ppi (`typst`) | `typst` prefix | `1,654×2,339` (`3,868,706` px) | `92.7 KiB` (`94,900` bytes) | `187 ms` | yes |
| A4 1-page PDF in `chrome-headless-shell` | `~/.cache/ms-playwright` | none (`net::ERR_ABORTED`) | `0` bytes | `394 ms` | failed |

## Setup

Add the scratch folder to `.gitignore` once so rendered pictures never pollute
`git status` or gate subjects:

```gitignore
.tmp/
```

If you render pages with Playwright's headless shell, show its cache read-only
in your own `~/.config/writfold/harness.toml` (or in `.writfold/harness.toml`
and accept it with `writfold --accept-tool-roots`):

```toml
schema = "writfold-harness/1"
[run]
tools = ["~/.cache/ms-playwright"]
```

## Rehearsal 1: a local web page

Start the server and the headless browser in **one** contained `run` command
with `"write": true` (and no `"network": true`). Write out your home folder in
place of `~`, because `HOME` is `/tmp` inside the sandbox:

```sh
mkdir -p .tmp/looks
/usr/bin/python3 -m http.server 8731 --bind 127.0.0.1 --directory _site >/dev/null 2>&1 &
server=$!
/usr/bin/python3 -c "import socket, time
for _ in range(40):
    try:
        socket.create_connection(('127.0.0.1', 8731), 0.1).close()
        break
    except OSError:
        time.sleep(0.05)"
/home/YOU/.cache/ms-playwright/chromium_headless_shell-*/*/chrome-headless-shell \
    --no-sandbox --window-size=1280,800 \
    --screenshot=.tmp/looks/page.png http://127.0.0.1:8731/
rc=$?
kill "$server" 2>/dev/null || true
wait "$server" 2>/dev/null || true
test "$rc" -eq 0 && test -s .tmp/looks/page.png
```

Then look at it with `read .tmp/looks/page.png`.

**Browser sandbox caveat:** Chromium's own sandbox cannot run inside Writfold's
system-call filter, so `--no-sandbox` is required. A hostile page that escaped
the renderer would have whatever the `run` command has (a writable work tree,
no network, and `.git`/`.writfold/`/KB read-only). Only render pages you would
run.

## Rehearsal 2: an SVG to PNG (and fitting oversized outputs)

On a machine with `librsvg2-bin` in `/usr/bin/rsvg-convert`, render in one
command with no extra folders shown:

```sh
mkdir -p .tmp/looks
rsvg-convert -w 1280 -o .tmp/looks/mock.png docs/design/picture-input/overview.svg
```

On a machine that has the `librsvg-2.so.2` and `libcairo.so.2` runtime
libraries without the `rsvg-convert` CLI (as on the measured host), render and
fit to all three picture limits in one command with no extra folders shown:

```sh
mkdir -p .tmp/looks
/usr/bin/python3 - docs/design/statusline/overview.svg .tmp/looks/mock.png <<'PY'
import ctypes, math, os, sys
src, dst = sys.argv[1].encode(), sys.argv[2].encode()
rsvg = ctypes.CDLL("librsvg-2.so.2")
cairo = ctypes.CDLL("libcairo.so.2")
class Rect(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double),
                ("w", ctypes.c_double), ("h", ctypes.c_double)]
rsvg.rsvg_handle_new_from_file.argtypes = [ctypes.c_char_p, ctypes.c_void_p]
rsvg.rsvg_handle_new_from_file.restype = ctypes.c_void_p
rsvg.rsvg_handle_get_intrinsic_size_in_pixels.argtypes = [
    ctypes.c_void_p, ctypes.POINTER(ctypes.c_double), ctypes.POINTER(ctypes.c_double)]
rsvg.rsvg_handle_get_intrinsic_size_in_pixels.restype = ctypes.c_int
rsvg.rsvg_handle_render_document.argtypes = [
    ctypes.c_void_p, ctypes.c_void_p, ctypes.POINTER(Rect), ctypes.c_void_p]
rsvg.rsvg_handle_render_document.restype = ctypes.c_int
cairo.cairo_image_surface_create.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_int]
cairo.cairo_image_surface_create.restype = ctypes.c_void_p
cairo.cairo_create.argtypes = [ctypes.c_void_p]
cairo.cairo_create.restype = ctypes.c_void_p
cairo.cairo_surface_write_to_png.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
cairo.cairo_surface_write_to_png.restype = ctypes.c_int
h = rsvg.rsvg_handle_new_from_file(src, None)
w, ht = ctypes.c_double(), ctypes.c_double()
ok = rsvg.rsvg_handle_get_intrinsic_size_in_pixels(h, ctypes.byref(w), ctypes.byref(ht))
iw, ih = (w.value, ht.value) if ok and w.value > 0 else (1280.0, 800.0)
s = min(1.0, 4096.0 / max(iw, ih), math.sqrt(8_847_360.0 / (iw * ih)))
for _ in range(4):
    W, H = max(1, int(iw * s)), max(1, int(ih * s))
    surf = cairo.cairo_image_surface_create(0, W, H)
    ctx = cairo.cairo_create(surf)
    vp = Rect(0.0, 0.0, float(W), float(H))
    rsvg.rsvg_handle_render_document(h, ctx, ctypes.byref(vp), None)
    cairo.cairo_surface_write_to_png(surf, dst)
    if os.path.getsize(dst) <= 1024 * 1024:
        break
    s *= 0.8
PY
```

If an already-rendered PNG exceeds `1 MiB`, `4,096` px on a side, or
`8,847,360` pixels, scale it down with `libcairo.so.2` (zero extra folders
shown) and look at the smaller copy:

```sh
/usr/bin/python3 - .tmp/looks/big.png .tmp/looks/fit.png <<'PY'
import ctypes, math, os, sys
src, dst = sys.argv[1].encode(), sys.argv[2].encode()
cairo = ctypes.CDLL("libcairo.so.2")
cairo.cairo_image_surface_create_from_png.argtypes = [ctypes.c_char_p]
cairo.cairo_image_surface_create_from_png.restype = ctypes.c_void_p
cairo.cairo_image_surface_get_width.argtypes = [ctypes.c_void_p]
cairo.cairo_image_surface_get_height.argtypes = [ctypes.c_void_p]
cairo.cairo_image_surface_create.argtypes = [ctypes.c_int, ctypes.c_int, ctypes.c_int]
cairo.cairo_image_surface_create.restype = ctypes.c_void_p
cairo.cairo_create.argtypes = [ctypes.c_void_p]
cairo.cairo_create.restype = ctypes.c_void_p
cairo.cairo_scale.argtypes = [ctypes.c_void_p, ctypes.c_double, ctypes.c_double]
cairo.cairo_set_source_surface.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.c_double, ctypes.c_double]
cairo.cairo_paint.argtypes = [ctypes.c_void_p]
cairo.cairo_surface_write_to_png.argtypes = [ctypes.c_void_p, ctypes.c_char_p]
im = cairo.cairo_image_surface_create_from_png(src)
iw, ih = cairo.cairo_image_surface_get_width(im), cairo.cairo_image_surface_get_height(im)
s = min(1.0, 4096.0 / max(iw, ih), math.sqrt(8_847_360.0 / (iw * ih)))
for _ in range(4):
    W, H = max(1, int(iw * s)), max(1, int(ih * s))
    out = cairo.cairo_image_surface_create(0, W, H)
    ctx = cairo.cairo_create(out)
    cairo.cairo_scale(ctx, W / iw, H / ih)
    cairo.cairo_set_source_surface(ctx, im, 0.0, 0.0)
    cairo.cairo_paint(ctx)
    cairo.cairo_surface_write_to_png(out, dst)
    if os.path.getsize(dst) <= 1024 * 1024:
        break
    s *= 0.8
PY
```

Then `read .tmp/looks/mock.png` (or `.tmp/looks/fit.png`).

## Rehearsal 3: a PDF page to PNG and extracted text

For an existing PDF, use `poppler-utils` (`pdftoppm` and `pdftotext` under
`/usr/bin`, zero extra folders shown) to produce both a PNG to look at and a
plain-text copy to read:

```sh
mkdir -p .tmp/looks
pdftoppm -png -singlefile -f 1 -l 1 -r 150 docs/report.pdf .tmp/looks/report-p1
pdftotext -f 1 -l 1 docs/report.pdf .tmp/looks/report-p1.txt
```

Then `read .tmp/looks/report-p1.txt` (a real text read with `coverage=whole`)
and `read .tmp/looks/report-p1.png` (a visual look with `coverage=unknown`). At
`150` dpi an A4 page is roughly `1,240×1,754` (`2.18M` pixels), well inside all
three bounds.

If the PDF is built from Typst source in the repository (and `poppler-utils` is
not installed), render page 1 directly from the `.typ` source with `typst`
shown read-only, and read the `.typ` source for text:

```sh
mkdir -p .tmp/looks
typst compile --format png --pages 1 --ppi 144 docs/report.typ .tmp/looks/report-p1.png
```

Do not rely on `chrome-headless-shell` for PDFs: it aborts with
`net::ERR_ABORTED` and writes no PNG.

## After an edit: re-render before looking again

`read` on a PNG sends the bytes on disk at that moment. Editing HTML, CSS, SVG
or Typst source does not update `.tmp/looks/*.png`. Always run the render
command again after an edit before calling `read` on the picture again.

## The look vs the mechanical check gate

Keep the two jobs apart:

- **The look** (`run` renders `.tmp/looks/page.png`, `read .tmp/looks/page.png`
  inspects it) is advisory. Its coverage is `unknown`. A guard rule that asks
  for `saw:file.read:.tmp/looks/*.png` stays unmet after the look and answers:

  ```text
  saw:file.read:.tmp/looks/*.png is not met: .tmp/looks/page.png was looked at, and a look is not a read. Nothing the agent can do meets this for a picture: narrow the rule's glob, or set the rule to mode = "audit".
  ```

- **The gate** is a mechanical command with an exit code that checks what must
  hold (that the build succeeds, no layout overflows, pixel diff stays within a
  bound, or rendered artifacts exist within picture limits) and files a receipt
  in the run.

Example mechanical check script `ci/check-look.sh` (POSIX `sh`, `wc`, `od`, no
extra folders needed):

```sh
#!/bin/sh
set -eu
png="${1:-.tmp/looks/page.png}"
test -f "$png"
sz=$(wc -c < "$png")
test "$sz" -ge 24 && test "$sz" -le 1048576
sig=$(od -An -tx1 -N8 "$png" | tr -d ' \n')
test "$sig" = "89504e470d0a1a0a"
set -- $(od -An -tu1 -j16 -N8 "$png")
w=$(( ($1 << 24) | ($2 << 16) | ($3 << 8) | $4 ))
h=$(( ($5 << 24) | ($6 << 16) | ($7 << 8) | $8 ))
test "$w" -ge 1 && test "$w" -le 4096
test "$h" -ge 1 && test "$h" -le 4096
test $(( w * h )) -le 8847360
```

Declare it as a contained mechanical gate (`.writfold/gates/render-check.toml`):

```toml
schema = "writfold-gate/1"
id = "render-check"
version = 1
class = "mechanical"
argv = ["sh", "ci/check-look.sh", ".tmp/looks/page.png"]
timeout_seconds = 60
scope = ["_site/**", "ci/check-look.sh"]
outputs = []
description = "rendered PNG exists and fits Writfold picture limits"
```

And, if a turn must not settle until that mechanical check passes, require the
gate in a stop rule (`.writfold/guards/render-gate.toml`):

```toml
schema = "writfold-guard-rule/1"
id = "render-gate"
event = "stop"
require = ["gate:render-check"]
action = "block"
limit = 2
description = "the turn does not end before render-check passes"
```

Run `writfold kb gate run render-check` to record the passing receipt. The gate
receipt settles the stop rule; the visual look does not.

## Two lines for a project instruction file

Copy these two lines into your project instructions (for example `AGENTS.md` or
`CLAUDE.md`):

```markdown
- Render pages, SVGs and PDF pages into `.tmp/looks/` (ignored by Git) in one contained command, re-render after any edit before reading the PNG again, and keep each PNG within `1 MiB`, `4,096` px per side and `8,847,360` pixels.
- A look (`read` on a PNG) is advisory and never satisfies a `saw:` rule or gate; run the project's mechanical check gate (`writfold kb gate run …`) for anything that must hold.
```

The harness integration test `look_recipe.rs` rehearses this contract: a rule
requiring `saw:file.read:.tmp/looks/*.png` stays unmet after a look with the
exact refusal above, while the mechanical gate beside it records a receipt that
satisfies a blocking stop rule, and when bubblewrap is available, contained
rendering persists only under `.tmp/looks/` and isolates loopback per sandbox.

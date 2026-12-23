"""The full screen (#873), through tmux.

    python3 full_pty.py path/to/writfold-agent path/to/writfold

A session takes the whole screen and keeps the prompt on the last rows. The
wheel, PgUp and Ctrl+Home move the transcript and new rows do not; dragging,
a double and a triple press select, and letting go copies; Ctrl+C with a
selection copies and clears nothing; the status box says how much is selected
and how the copy went, in the pager too, and a program that fails is said
until a key; the pager and a resize give the screen back whole; leaving gives the shell's screen back and says how to go on.
No clipboard program of this machine is run: every name has a fake of the
test's own first on the path, the Windows folders are off it, and nothing says
this is WSL. Exits 1 on the first failure.
"""
import http.server
import json
import os
import subprocess
import sys
import tempfile
import threading
import time

AGENT = os.path.abspath(sys.argv[1])
WRITFOLD = os.path.abspath(sys.argv[2])
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = tempfile.mkdtemp()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'r').read()
REQUESTS = []


DELTA = '"delta":"is open."'


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append((self.headers.get('Authorization'), self.rfile.read(length).decode()))
        rows = '\\n'.join(f'row {n:02d} of src/a-b.rs:{len(REQUESTS)} end' for n in range(60))
        stream = TEXT.replace(DELTA, f'"delta":"{rows}"').encode()
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Content-Length', str(len(stream)))
        self.end_headers()
        self.wfile.write(stream)

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)


def run(*cmd, cwd=KB):
    return subprocess.check_output(cmd, cwd=cwd, text=True, stderr=subprocess.STDOUT)


os.makedirs(KB)
run('git', 'init', '-q', '-b', 'fix/limit')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/src/config.rs', 'pub const DEFAULT_MS: u64 = 5;\n')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
out = subprocess.check_output([WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo',
                               '--task', 'review', '--note', 'start'], cwd=KB, text=True)
RUN = next(word for word in out.split() if word.startswith('run-'))


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-S', '-200').splitlines()


def fail(what):
    print('FAIL:', what)
    print('\n'.join(screen()))
    subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
    sys.exit(1)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if any(word in line for line in screen()):
            return
    fail(f'never showed: {word}')



JOURNALS = f'{KB}/.git/writfold/journal'


def command(extra):
    return (f'HOME={ROOT}/home OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
            f'"{AGENT}" --kb "{KB}" {extra}')


def start(name, extra):
    tmux('new-session', '-d', '-s', name, '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
         command(extra) + '; echo "exit=$?"; sleep 120')


def pane(name):
    return tmux('capture-pane', '-p', '-S', '-200', '-t', name)


def until(name, word, tries=60):
    for _ in range(tries):
        if word in pane(name):
            return
        time.sleep(0.25)
    print(pane(name))
    fail(f'{name} never showed: {word}')


def bar(name):
    """The status box's place and facts, as they are now."""
    rows = pane(name).splitlines()
    return ' '.join(next((row for row in reversed(rows) if row.startswith(edge)), '') for edge in ('╭─', '│  '))


def until_bar(name, word):
    for _ in range(60):
        if word in bar(name):
            return
        time.sleep(0.25)
    print(pane(name))
    fail(f'{name}: the status box never said {word}')


def line(name, words):
    tmux('send-keys', '-t', name, '-l', words)
    time.sleep(0.4)
    tmux('send-keys', '-t', name, 'Enter')


def asked(count):
    for _ in range(60):
        if len(REQUESTS) >= count:
            return json.loads(REQUESTS[count - 1][1])['input']
        time.sleep(0.25)
    fail(f'request {count} was never sent')


# The clipboard is a program of this test's own, first on the path. Every
# other name the harness knows is a fake that is noted if it is ever run.
CLIP = f'{ROOT}/clip'
BROKEN = f'{ROOT}/broken'
STRAY = f'{ROOT}/stray'
put(f'{ROOT}/bin/xclip', f'#!/bin/sh\nif [ -e "{BROKEN}" ]; then cat >/dev/null; '
    f'echo "Error: no display here" >&2; exit 1; fi\ncat > "{CLIP}.$$" && mv "{CLIP}.$$" "{CLIP}"\n')
for name in ('clip.exe', 'powershell.exe', 'wl-copy', 'pbcopy'):
    put(f'{ROOT}/bin/{name}', f'#!/bin/sh\necho {name} >> "{STRAY}"\nexit 1\n')
# Tried after xclip, so only while that one is broken.
put(f'{ROOT}/bin/xsel', f'#!/bin/sh\n[ -e "{BROKEN}" ] || echo xsel >> "{STRAY}"\nexit 1\n')
for name in os.listdir(f'{ROOT}/bin'):
    os.chmod(f'{ROOT}/bin/{name}', 0o755)
for name in ('WSL_DISTRO_NAME', 'WAYLAND_DISPLAY', 'SSH_CONNECTION', 'SSH_TTY', 'WRITFOLD_SCREEN'):
    os.environ.pop(name, None)
PATH = ':'.join([f'{ROOT}/bin'] + [folder for folder in os.environ['PATH'].split(':')
                                   if not folder.startswith('/mnt/')])


def shown():
    """The screen's rows, as they are now."""
    return tmux('capture-pane', '-p', '-t', 'one').split('\n')[:30]


def expect(what, check, tries=40):
    for _ in range(tries):
        if check(shown()):
            return
        time.sleep(0.25)
    fail(what)


def row_of(word):
    for at, text in enumerate(shown()):
        if word in text:
            return at + 1, text.index(word) + 1
    fail(f'not on the screen: {word}')


def mouse(button, row, column, end='M'):
    tmux('send-keys', '-t', 'one', '-l', f'\x1b[<{button};{column};{row}{end}')


def press(row, column, times=1):
    for _ in range(times):
        mouse(0, row, column)
        mouse(0, row, column, 'm')


def copied(want):
    for _ in range(40):
        if os.path.exists(CLIP):
            got = open(CLIP).read()
            os.remove(CLIP)
            if got != want:
                fail(f'copied {got!r}, not {want!r}')
            return
        time.sleep(0.25)
    fail(f'nothing was copied; expected {want!r}')


def key(name):
    tmux('send-keys', '-t', 'one', name)


def prompt_at_the_bottom(rows):
    return len(rows) == 30 and rows[-1].startswith('╰─') and rows[-3].startswith('╭─')


tmux('new-session', '-d', '-s', 'one', '-x', '100', '-y', '30', '-c', KB, 'sh', '-c',
     'echo BEFORE; env -u TMUX -u WSL_DISTRO_NAME -u WAYLAND_DISPLAY DISPLAY=:9 PATH="' + PATH + '" '
     + command(f'--run {RUN} --session s-full') + '; echo "exit=$?"; sleep 120')
expect('the status box is on the last rows', prompt_at_the_bottom)
if any('BEFORE' in row for row in shown()):
    fail('the shell is still on the screen')
print('ok   the session has the whole screen, the prompt on the last rows')
line('one', 'First.')
expect('the end of the answer is shown', lambda rows: any('row 59' in r for r in rows)
       and any('done' in r for r in rows) and prompt_at_the_bottom(rows))
mouse(64, 5, 5)
expect('the wheel moves the transcript', lambda rows: any('ctrl+end' in r for r in rows)
       and not any('row 59' in r for r in rows) and prompt_at_the_bottom(rows))
key('PageUp')
key('PageUp')
time.sleep(0.5)
top = [r for r in shown() if 'row ' in r][0]
key('C-Home')
expect('ctrl+home goes to the start', lambda rows: any('❯ First.' in r for r in rows))
key('C-End')
expect('ctrl+end goes to the end', lambda rows: any('row 59' in r for r in rows)
       and not any('ctrl+end' in r for r in rows))
print('ok   the wheel, PgUp, ctrl+home and ctrl+end move the transcript only')

row, column = row_of('row 50')
mouse(0, row, column)
mouse(32, row, column + 10)
mouse(32, row + 1, column + 5)
expect('the status box counts while the button is held',
       lambda rows: any('selecting · 2 lines, 32 characters · let go to copy' in r for r in rows))
if os.path.exists(CLIP):
    fail('copied while the button is held')
mouse(0, row + 1, column + 5, 'm')
copied('row 50 of src/a-b.rs:1 end\nrow 51')
expect('it says which program took it',
       lambda rows: '✓ copied 2 lines, 32 characters · with xclip' in rows[-1])
mouse(0, row, column)
mouse(32, row, column + 10)
expect('selecting again', lambda rows: 'selecting' in rows[-1])
key('Escape')
expect('esc drops it', lambda rows: 'selecting' not in rows[-1])
mouse(0, row, column + 10, 'm')
time.sleep(0.5)
if os.path.exists(CLIP):
    fail('a dropped selection was copied')
put(BROKEN, '')
mouse(0, row, column)
mouse(32, row + 1, column + 5)
mouse(0, row + 1, column + 5, 'm')
failed = '✗ not copied: xclip: Error: no display here'
expect('a failure says why', lambda rows: failed in rows[-1])
time.sleep(4)
if failed not in shown()[-1]:
    fail('a failure must stay until a key')
tmux('send-keys', '-t', 'one', '-l', 'x')
expect('a key ends it', lambda rows: 'not copied' not in rows[-1])
key('BSpace')
os.remove(BROKEN)
press(row, column + 12, 2)
copied('src/a-b.rs:1')
time.sleep(0.6)
press(row, column + 12, 3)
for _ in range(40):
    got = open(CLIP).read() if os.path.exists(CLIP) else None
    if got == 'row 50 of src/a-b.rs:1 end':
        break
    time.sleep(0.25)
if got != 'row 50 of src/a-b.rs:1 end':
    fail(f'three presses take the line: {got!r}')
os.remove(CLIP)
print('ok   dragging, two and three presses select, and letting go copies')
tmux('send-keys', '-t', 'one', '-l', 'half a thought')
time.sleep(0.5)
press(row, column + 12, 2)
copied('src/a-b.rs:1')
key('C-c')
copied('src/a-b.rs:1')
if not any('half a thought' in r for r in shown()):
    fail('ctrl+c with a selection copies it and leaves the prompt')
key('C-c')
expect('the next ctrl+c is the prompt\'s', lambda rows: not any('half a thought' in r for r in rows))
print('ok   ctrl+c copies a selection first')

key('C-o')
expect('the pager opens', lambda rows: any('output · rows' in r for r in rows))
row, column = row_of('row 50')
mouse(0, row, column)
mouse(32, row + 1, column + 5)
expect('the pager counts too', lambda rows: any('selecting · 2 lines' in r for r in rows))
mouse(0, row + 1, column + 5, 'm')
copied('row 50 of src/a-b.rs:1 end\nrow 51')
expect('the pager says it before its row count',
       lambda rows: any('✓ copied 2 lines, 32 characters · output · rows' in r for r in rows))
key('q')
expect('and closes', prompt_at_the_bottom)
tmux('resize-window', '-t', 'one', '-x', '70', '-y', '24')
time.sleep(1)
rows = tmux('capture-pane', '-p', '-t', 'one').split('\n')[:24]
if not rows[-1].startswith('╰─') or sum('row 59' in r for r in rows) != 1:
    fail('a resize lays the screen out again')
print('ok   the pager and a resize give the screen back whole')
key('C-Home')
time.sleep(0.5)
line('one', 'Second.')
until('one', 'a-b.rs:2')
print('ok   sending goes to the end')
time.sleep(1)
key('C-d')
until('one', 'exit=0')
after = tmux('capture-pane', '-p', '-t', 'one')
if 'BEFORE' not in after or 'writfold --resume s-full' not in after or 'row 5' in after:
    fail('leaving gives the shell back and says how to go on')
print('ok   leaving gives the shell back and says how to go on')
if os.path.exists(STRAY):
    fail(f'a program that should not run did: {open(STRAY).read()!r}')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])

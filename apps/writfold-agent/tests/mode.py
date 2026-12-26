"""The four modes, Shift+Tab and the box of open (#1297, #1298), through tmux.

    python3 mode.py path/to/writfold-agent path/to/writfold

A real session names its mode first on the status line, `auto` to begin
with. Shift+Tab goes confirm, auto, flow; open is not a stop until the
operator allows it. `/mode open` shows a box that starts on No; after a yes
OPEN is a stop too, and a command then runs with no sandbox and no box. A
kept yes is written into the operator's own file; `--open` starts in open;
a file's `start = "open"` does not. Exits 1 on the first failure.
"""
import http.server
import json
import os
import subprocess
import sys
import threading
import time

import own_home

# These look at the shell's scrollback; the full screen is full_pty.py's.
os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = own_home.binary(1)
WRITFOLD = own_home.binary(2)
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = own_home.folder()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
READ = open(os.path.join(FIXTURES, 'call.sse')).read()
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()
# Outside the work tree, and in /tmp, which a contained command has its own of.
OUTSIDE = os.path.join(ROOT, 'outside.txt')


def calls(tool, args):
    """The recorded call, asking for `tool` with `args` in place of its read."""
    rows = []
    for event in READ.split('\n\n'):
        if 'function_call_arguments.delta' in event:
            continue
        head, _, data = event.partition('data: ')
        if not data:
            continue
        data = json.loads(data)
        if 'arguments' in data:
            data['arguments'] = json.dumps(args)
        if data.get('item', {}).get('type') == 'function_call':
            data['item']['name'] = tool
            if data['item']['arguments']:
                data['item']['arguments'] = json.dumps(args)
        rows.append(f'{head}data: {json.dumps(data)}\n\n')
    return ''.join(rows).encode()


# The reserved places stay reserved for `edit` in open as in every mode.
STREAMS = [calls('run', {'command': f'echo ran > {OUTSIDE}; echo wrote'}), TEXT,
           calls('edit', {'path': '.git/description', 'create': 'x\n'}), TEXT,
           calls('edit', {'path': '.writfold/harness.toml', 'create': 'x\n'}), TEXT,
           calls('run', {'command': f'touch {OUTSIDE}.started; sleep 4; echo slept'}), TEXT]
REQUESTS = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append((self.headers.get('Authorization'), self.rfile.read(length).decode()))
        stream = STREAMS[min(len(REQUESTS), len(STREAMS)) - 1]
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
run('git', 'init', '-q')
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
    own_home.kill_server(SOCK)
    sys.exit(1)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if any(word in line for line in screen()):
            return
    fail(f'never showed: {word}')




def start(session, more='', env='', width=110):
    tmux('new-session', '-d', '-x', str(width), '-y', '40', '-c', KB, 'sh', '-c',
         f'{env} OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
         f'"{AGENT}" --kb "{KB}" --run {RUN} --session {session} --model openai {more}; '
         'echo "exit=$?"; sleep 120')
    time.sleep(1.2)


def leave():
    tmux('send-keys', 'C-c')
    tmux('send-keys', 'C-c')
    wait_for('exit=')
    own_home.kill_server(SOCK)
    time.sleep(0.3)


def shown():
    return '\n'.join(screen())


def status():
    """The status line: the mode's name and what it asks stand in it."""
    return own_home.status_line(shown())


def wait_status(word):
    for _ in range(40):
        time.sleep(0.25)
        if f" {word.replace(' · ', ' ')} " in f' {status()} ':
            return
    fail(f'the status line never showed {word}: {status()!r}')


def shift_tab(to):
    tmux('send-keys', 'BTab')
    wait_status(to)


def typed(words):
    tmux('send-keys', '-l', words)
    time.sleep(0.3)
    tmux('send-keys', 'Enter')


start('s-mode')
wait_status('auto · asks beyond the work tree')
print('ok   the status line starts with auto and what it asks')
if 'shift+tab mode' not in shown():
    fail('the footer does not name shift+tab')
print('ok   the footer names shift+tab')
shift_tab('flow')
wait_for('`/mode open` turns the sandbox off')
print('ok   shift+tab goes to flow, which says how open is reached')
shift_tab('confirm · asks before every change')
shift_tab('auto')
print('ok   three stops: open is not one yet')

# `/mode` is a screen (#1435): the engine's word for the mode under the
# cursor, and `enter` switches to it.
typed('/mode')
wait_for('In auto')
for words in ('● now', 'set by', 'asks once a branch', 'esc back', 'enter use it'):
    if words not in shown():
        fail(f'the screen does not show: {words}')
tmux('send-keys', 'Down')
wait_for('In flow')
tmux('send-keys', 'Down')
wait_for('In open')
wait_for('Commands run as you')
tmux('send-keys', 'Escape')
wait_status('auto · asks beyond the work tree')
if 'set by' in shown():
    fail('the screen did not close')
print('ok   /mode lists what each mode asks, and esc leaves')
typed('/mode')
wait_for('In auto')
tmux('send-keys', 'Up')
wait_for('In confirm')
tmux('send-keys', 'Enter')
wait_status('confirm · asks before every change')
print('ok   enter switches to the mode under the cursor')
shift_tab('auto')

typed('/mode open')
wait_for('Open: no sandbox, nothing is asked')
for words in ('takes back the conversation only', '1. Yes, for this session',
              '2. Yes, and keep it in Shift+Tab', '❯ 3. No'):
    if words not in shown():
        fail(f'the box does not show: {words}')
own_home.box_takes_keys(screen)
tmux('send-keys', 'Enter')
wait_for('open stays off')
wait_status('auto')
print('ok   the box starts on No, and No changes nothing')

typed('/mode open')
wait_for('Open: no sandbox')
own_home.box_takes_keys(screen)
tmux('send-keys', 'Up')
tmux('send-keys', 'Up')
time.sleep(0.8)
tmux('send-keys', 'Enter')
wait_status('OPEN no sandbox, nothing is asked')
wait_for('OPEN: commands run as you')
print('ok   a yes for the session turns open on and says what it gives up')
shift_tab('confirm')
shift_tab('auto')
shift_tab('flow')
shift_tab('OPEN')
print('ok   and open is then a stop of shift+tab, with no box')

typed('write it')
wait_for('wrote')
for _ in range(40):
    if len(REQUESTS) >= 2:
        break
    time.sleep(0.25)
if not os.path.exists(OUTSIDE):
    fail('the command ran contained: the file outside is not there')
if 'ran outside the sandbox' not in REQUESTS[-1][1]:
    fail('the result does not say it ran outside the sandbox')
print('ok   in open a command runs with no sandbox and no box')
for asked, at in (('change the git folder', 4), ('change the policy', 6)):
    time.sleep(1.0)
    typed(asked)
    for _ in range(40):
        if len(REQUESTS) >= at:
            break
        time.sleep(0.25)
    if len(REQUESTS) < at or 'is in a reserved place' not in REQUESTS[at - 1][1]:
        fail(f'edit wrote a reserved place in open: {asked}')
if os.path.exists(f'{KB}/.writfold/harness.toml'):
    fail('the file was made')
print('ok   in open edit and create still refuse the reserved places')
# Another worktree of the repository commits while a command runs (#1311).
other = os.path.join(ROOT, 'other')
run('git', 'worktree', 'add', '-q', '-b', 'beside', other)
time.sleep(1.0)
typed('wait a while')
for _ in range(40):
    if os.path.exists(f'{OUTSIDE}.started'):
        break
    time.sleep(0.25)
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q',
    '--allow-empty', '-m', 'beside', cwd=other)
for _ in range(60):
    if len(REQUESTS) >= 8:
        break
    time.sleep(0.25)
if len(REQUESTS) < 8 or 'slept' not in REQUESTS[7][1] or 'violation' in REQUESTS[7][1]:
    fail('a commit of another worktree is called a violation in open')
run('git', 'worktree', 'remove', '--force', other)
print('ok   in open a commit of another worktree is no violation')
leave()
journal = open(f'{KB}/.git/writfold/journal/session-s-mode.jsonl').read()
if '"allow_open":false' not in journal or journal.count('"mode"') < 7:
    fail('the journal does not hold the yes and each switch')
print('ok   the journal holds the yes and each switch')

start('s-mode')
wait_status('auto')
wait_for('was open; now auto')
shift_tab('flow')
shift_tab('confirm')
print('ok   a resume starts in auto, and the session yes is gone')
typed('/mode auto')
wait_status('auto')
typed('/mode open')
wait_for('Open: no sandbox')
own_home.box_takes_keys(screen)
tmux('send-keys', 'Up')
time.sleep(0.8)
tmux('send-keys', 'Enter')
wait_status('OPEN')
leave()
MINE = os.path.join(os.environ['HOME'], '.config', 'writfold', 'harness.toml')
if 'open_in_cycle = true' not in open(MINE).read():
    fail('the kept yes is not in the own file')
print('ok   a kept yes is written into the own file')

start('s-kept')
wait_status('auto')
shift_tab('flow')
shift_tab('OPEN')
shift_tab('confirm')
print('ok   and a later session has four stops')
leave()

put(MINE, 'schema = "writfold-harness/1"\n[mode]\nstart = "open"\n')
start('s-file')
wait_status('auto')
wait_for('open is only ever asked for')
print('ok   a file does not start a session open, and says so')
leave()

os.remove(MINE)
start('s-flag', '--open')
wait_status('OPEN')
wait_for('OPEN: commands run as you')
if '── OPEN ──' not in shown():
    fail('the frame of the prompt does not name OPEN')
print('ok   the frame of the prompt names OPEN')
shift_tab('confirm')
shift_tab('auto')
shift_tab('flow')
shift_tab('OPEN')
print('ok   --open starts in open and keeps it in the cycle')
leave()

# Narrow, without colour: the name stays, in brackets for the fill.
start('s-bare', '--open', env='NO_COLOR=1', width=60)
wait_for('[OPEN]')
print('ok   at sixty columns without colour OPEN keeps its name')
leave()
refused = subprocess.run([AGENT, '--kb', KB, '--run', RUN, '--open', '--prompt', 'x'],
                         cwd=KB, capture_output=True, text=True, stdin=subprocess.DEVNULL,
                         env=dict(os.environ, OPENAI_API_KEY=KEY, OPENAI_BASE_URL=BASE))
if refused.returncode != 2 or 'a person at the terminal' not in refused.stderr:
    fail(f'--open with --prompt was not refused: {refused.returncode} {refused.stderr}')
print('ok   --open is refused for a sitting a program drives')

put(f'{KB}/.writfold/harness.toml', 'schema = "writfold-harness/1"\n[mode]\nmost = "auto"\n')
start('s-ceiling')
wait_status('auto')
shift_tab('confirm')
wait_for('this project allows at most auto')
typed('/mode open')
time.sleep(0.8)
if 'Open: no sandbox' in shown():
    fail('the box shows under a ceiling')
wait_status('confirm')
print('ok   a project ceiling holds, and says so')
leave()
start('s-refused', '--open')
wait_for('open is refused')
wait_for('exit=')
print('ok   and --open is refused at start')
own_home.kill_server(SOCK)
server.shutdown()
print('mode: all ok')

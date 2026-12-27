"""`/show-plan` while the agent works, through tmux (#1655).

    python3 show_plan_live_pty.py path/to/writfold-agent path/to/writfold [--show]

The screen is open while the agent runs a gate and advances a step: the step
reads done and the next one current before the turn ends. A turn of twenty
`kb` calls takes no longer with the screen open than without it, and none
answers `index=behind`. An index another process holds reads `index busy`
and is read again on its own once it is free. Exits 1 on the first failure.
"""

import glob
import http.server
import json
import os
import sqlite3
import subprocess
import sys
import threading
import time

import own_home

os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = own_home.binary(1)
WRITFOLD = own_home.binary(2)
SHOW = '--show' in sys.argv
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = own_home.folder()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'r').read()
# What the provider answers, in order: a call, or an event to wait for.
ANSWERS = []
BODIES = []
OPENED = threading.Event()
SEEN = threading.Event()


def call(line, n):
    """The recorded call, as one `kb` call with `line`."""
    args = json.dumps({'line': line})
    rows = []
    for event in open(os.path.join(FIXTURES, 'call.sse')).read().split('\n\n'):
        head, _, data = event.partition('data: ')
        if not data or 'function_call_arguments.delta' in event:
            continue
        data = json.loads(data)
        if 'arguments' in data:
            data['arguments'] = args
        item = data.get('item', {})
        if item.get('type') == 'function_call':
            item['name'] = 'kb'
            item['call_id'] = f'call_{n}'
            if item['arguments']:
                item['arguments'] = args
        rows.append(f'{head}data: {json.dumps(data)}\n\n')
    return ''.join(rows)


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        BODIES.append(self.rfile.read(int(self.headers.get('Content-Length', '0'))).decode())
        answer = ANSWERS.pop(0) if ANSWERS else TEXT
        while isinstance(answer, threading.Event):
            answer.wait(timeout=90)
            answer = ANSWERS.pop(0) if ANSWERS else TEXT
        data = answer.encode()
        try:
            self.send_response(200)
            self.send_header('Content-Type', 'text/event-stream')
            self.send_header('Content-Length', str(len(data)))
            self.end_headers()
            self.wfile.write(data)
        except OSError:
            pass

    def log_message(self, *args):
        pass


server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
BASE = f'http://127.0.0.1:{server.server_address[1]}'


def put(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as out:
        out.write(text)


def run(*cmd):
    return subprocess.check_output(cmd, cwd=KB, text=True, stderr=subprocess.STDOUT)


os.makedirs(KB)
run('git', 'init', '-q', '-b', 'main')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/src/config.rs', 'pub const DEFAULT_MS: u64 = 5;\n')
put(f'{KB}/.writfold/gates/unit.toml',
    'schema = "writfold-gate/1"\nid = "unit"\nversion = 1\nclass = "mechanical"\n'
    'argv = ["true"]\ntimeout_seconds = 30\nscope = ["src/**"]\noutputs = []\n')
put(f'{KB}/.writfold/plans/change.toml',
    'schema = "writfold-plan/1"\nname = "change"\n'
    'steps = ["research: unit", "docs: unit", "deliver: unit"]\n')
run('git', 'add', '-A')
run('git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', 'commit', '-q', '-m', 'fixture')
run(WRITFOLD, 'kb', 'checkpoint', '--new-run', '--project', 'demo', '--task', 'review',
    '--note', 'start')
run(WRITFOLD, 'kb', 'plan', 'set', 'change')


def tmux(*args):
    return subprocess.check_output(['tmux', '-S', SOCK, '-f', '/dev/null', *args], text=True)


def screen():
    return tmux('capture-pane', '-p', '-t', 'one')


def fail(what):
    print('FAIL:', what)
    print(screen())
    for body in BODIES[-1:]:
        print([item.get('output', '')[:600] for item in json.loads(body).get('input', [])
               if item.get('type') == 'function_call_output'])
    own_home.kill_server(SOCK)
    sys.exit(1)


def until(word, seconds=60):
    end = time.monotonic() + seconds
    while word not in screen():
        if time.monotonic() > end:
            fail(f'never showed: {word}')
        time.sleep(0.1)


def gone(word):
    end = time.monotonic() + 20
    while word in screen():
        if time.monotonic() > end:
            fail(f'still shown: {word}')
        time.sleep(0.1)


def keys(*names):
    for name in names:
        tmux('send-keys', '-t', 'one', name)
        time.sleep(0.2)


def line(words):
    tmux('send-keys', '-t', 'one', '-l', words)
    time.sleep(0.2)
    keys('Enter')


def show(name):
    if SHOW:
        time.sleep(0.3)
        print(f'---- {name}')
        print(screen().rstrip())


def twenty(screen_open, first):
    """A turn of twenty `kb` calls: the seconds from the first request to
    the one that follows the last call's output."""
    before = len(BODIES)
    gate = threading.Event()
    ANSWERS.append(gate)
    ANSWERS.extend(call('plan status', first + n) for n in range(20))
    ANSWERS.append(TEXT)
    line('look twenty times')
    until('esc interrupt')
    if screen_open:
        line('/show-plan')
        until('Plan  change')
    began = time.monotonic()
    gate.set()
    end = began + 120
    while len(BODIES) < before + 21:
        if time.monotonic() > end:
            fail(f'the twenty calls did not end: {len(BODIES) - before} requests')
        time.sleep(0.05)
    took = time.monotonic() - began
    if screen_open:
        keys('Escape')
        gone('Plan  change')
    gone('esc interrupt')
    return took


command = (f'HOME={ROOT}/home OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} '
           f'XDG_STATE_HOME={ROOT}/state "{AGENT}" --kb "{KB}" --model-id gpt-6.3-astra')
tmux('new-session', '-d', '-s', 'one', '-x', '119', '-y', '36', '-c', KB, 'sh', '-c',
     command + '; echo "exit=$?"; sleep 180')
until('esc esc rewind')

# The agent advances a step while the screen is open.
ANSWERS.extend([OPENED, call('gate run unit', 1), call('plan advance', 2), SEEN, TEXT])
line('do the first step')
until('esc interrupt')
line('/show-plan')
until('step 1 of 3')
OPENED.set()
until('step 2 of 3')
until('research closed, docs is next')
if 'working' not in screen():
    fail('the turn had ended before the screen said the step was closed')
show('advanced while the turn runs')
SEEN.set()
keys('Escape')
gone('Plan  change')
gone('esc interrupt')

# Twenty kb calls are not slowed by the open screen.
closed = twenty(False, 100)
opened = twenty(True, 200)
if opened > closed * 1.5 + 2:
    fail(f'twenty calls took {opened:.1f} s with the screen open, {closed:.1f} s without')
if any('index=behind' in body for body in BODIES):
    fail('a call answered index=behind')
print(f'ok: twenty calls took {closed:.1f} s closed and {opened:.1f} s with the screen open')

# An index another process holds: said, and read again once it is free.
(file,) = glob.glob(f'{KB}/.git/writfold/*.sqlite')
held = sqlite3.connect(file, isolation_level=None)
held.execute('PRAGMA locking_mode = EXCLUSIVE')
held.execute('BEGIN EXCLUSIVE')
line('/show-plan')
until('index busy', 10)
show('the index held by another process')
held.execute('ROLLBACK')
held.close()
freed = time.monotonic()
gone('index busy')
until('judged ', 10)
if time.monotonic() - freed > 5:
    fail('the screen was late to read the freed index')
keys('Escape')
own_home.kill_server(SOCK)
print('ok: the screen followed the agent, and an index held elsewhere was read once free')

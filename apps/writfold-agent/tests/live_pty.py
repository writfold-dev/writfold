"""A real session from a terminal (#454), through tmux.

    python3 live_pty.py path/to/writfold-agent path/to/writfold

Runs `writfold-agent --model openai` (no --prompt: the interactive edge)
against a server on this machine that plays two recorded streams (a read
call, then text), types a prompt and checks the screen: the call, its
result, the answer, the footer, and that the key is nowhere on screen or in
the project. Context over WRITFOLD_COMPACT_AT asks for a compaction after
the turn, which has nothing to drop here (`compact_pty.py` makes a cut). The project's AGENTS.md (#846) is shown at start and is first in
every request; an edit of it is told at the end of the turn, and the next
start of the same session gives the new text and says it changed. Exits 1 on
the first failure.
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
STREAMS = [open(os.path.join(FIXTURES, name), 'rb').read() for name in ('call.sse', 'text.sse')]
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
run('git', 'init', '-q', '-b', 'fix/limit')
put(f'{KB}/inventory/assets/.gitkeep', '')
put(f'{KB}/src/config.rs', 'pub const DEFAULT_MS: u64 = 5;\n')
put(f'{KB}/AGENTS.md', 'In this project a plover is a flaky test.\n')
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


def start(name):
    tmux('new-session', '-d', '-s', name, '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
         f'HOME={ROOT}/home OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state WRITFOLD_COMPACT_AT=100 '
         f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-live --model openai; '
         'echo "exit=$?"; sleep 120')
    time.sleep(1.0)


def told(request):
    """The instructions row of a request: the first item, and only there."""
    items = json.loads(request[1])['input']
    rows = [n for n, item in enumerate(items) if 'PROJECT INSTRUCTIONS' in json.dumps(item)]
    if rows != [0] or items[0]['role'] != 'developer':
        fail(f'the instructions row is at {rows}, not once and first')
    return items[0]['content']


start('one')
wait_for('Instructions(1 file)')
wait_for('│  auto · asks beyond the work tree · gpt-6.3-astra')
wait_for(f'╭─ {KB} · fix/limit · 1 changed')
print('ok   the status box names the folder, the branch and the changes')
put(f'{KB}/AGENTS.md', 'In this project a plover is a slow test.\n')
tmux('send-keys', '-l', 'Check the config default.')
tmux('send-keys', 'Enter')
wait_for('Café is open.')
text = '\n'.join(screen())
for word in ('Read(src/config.rs)', 'Café is open.'):
    if word not in text:
        fail(f'missing: {word}')
    print('ok  ', word)
if len(REQUESTS) != 2:
    fail(f'expected 2 requests, saw {len(REQUESTS)}')
for request in REQUESTS:
    if 'a plover is a flaky test' not in told(request):
        fail('a request does not say what the session started with')
print('ok   each request starts with AGENTS.md as it was at session start')
wait_for('AGENTS.md changed; this session keeps')
wait_for('fix/limit · 2 changed')
print('ok   the changes are counted again when the turn ends')
if REQUESTS[0][0] != f'Bearer {KEY}':
    fail('the key was not sent as a bearer header')
if KEY in text:
    fail('the key is on the screen')
tmux('send-keys', 'C-c')
tmux('send-keys', 'C-c')
wait_for('exit=')
for dirpath, _, names in os.walk(KB):
    for name in names:
        with open(os.path.join(dirpath, name), 'rb') as handle:
            if KEY.encode() in handle.read():
                fail(f'the key is in {dirpath}/{name}')
print('ok   the key is in no file of the project')
journal = open(f'{KB}/.git/writfold/journal/session-s-live.jsonl').read()
if '"compact":{"asked":null}' not in journal or '"weighed":{"agent":0,"dropped":0,' not in journal:
    fail('no compaction was asked for: the context passed the limit')
if '"cut":' in journal or 'nothing to drop' in '\n'.join(screen()):
    fail('a cut that nobody asked for and that drops nothing must be silent')
print('ok   a compaction was asked for after the turn, and with nothing to drop nothing was cut')
tmux('kill-server')
start('two')
wait_for('changed since this session last ran')
tmux('send-keys', '-l', 'What is a plover?')
tmux('send-keys', 'Enter')
for _ in range(60):
    if len(REQUESTS) > 2:
        break
    time.sleep(0.25)
else:
    fail('the resumed session sent no request')
row = told(REQUESTS[2])
if 'slow test' not in row or 'flaky' in REQUESTS[2][1]:
    fail('the resumed session was not given the file as it is now')
print('ok   the resumed session has the new text and says it changed')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])

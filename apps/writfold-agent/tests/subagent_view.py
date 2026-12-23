"""Two children run in parallel on the loopback provider; Ctrl+T opens the
first one's live transcript, Ctrl+T moves
to the second, Esc returns to main, and the parent still gets both reports.

    python3 subagent_view.py path/to/writfold-agent path/to/writfold

Exits 1 on the first failure.
"""

import http.server
import os
import re
import subprocess
import sys
import tempfile
import threading
import time

# These look at the shell's scrollback; the full screen is full_pty.py's.
os.environ['WRITFOLD_SCREEN'] = 'inline'

AGENT = os.path.abspath(sys.argv[1])
WRITFOLD = os.path.abspath(sys.argv[2])
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = tempfile.mkdtemp()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
SPAWNS = open(os.path.join(FIXTURES, 'two_spawns.sse'), 'rb').read()
TEXT = open(os.path.join(FIXTURES, 'text.sse'), 'rb').read().decode()
GAP = 3.0
REQUESTS = []


def saying(said):
    return TEXT.replace('is open.', said).replace('Café', '')


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        body = self.rfile.read(length).decode()
        REQUESTS.append(body)
        if 'function_call_output' in body:
            stream = saying('Both are in.')
        elif 'task-alpha' in body:
            stream = saying('alpha found a')
        elif 'task-beta' in body:
            stream = saying('beta found b')
        else:
            stream = SPAWNS.decode()
        slow = 'task-' in body and 'function_call_output' not in body
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Connection', 'close')
        self.end_headers()
        for block in stream.split('\n\n'):
            self.wfile.write((block + '\n\n').encode())
            self.wfile.flush()
            if slow and 'output_text.delta' in block:
                time.sleep(GAP)
        self.close_connection = True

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
    subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
    sys.exit(1)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if any(word in line for line in screen()):
            return
    fail(f'never showed: {word}')


tmux('new-session', '-d', '-x', '100', '-y', '40', '-c', KB, 'sh', '-c',
     f'OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-view --model openai; '
     'echo "exit=$?"; sleep 120')
time.sleep(1.0)
tmux('send-keys', '-l', 'look at both')
tmux('send-keys', 'Enter')
wait_for('ctrl+t child')
print('ok   the footer names ctrl+t while children run')
rows = [row for row in screen() if re.search(r'[●○✓✗] (main|alpha|beta) ', row)]
ends = {name: row for row in rows for name in ('main', 'alpha', 'beta') if f' {name} ' in row}
if set(ends) != {'main', 'alpha', 'beta'}:
    fail(f'not every agent has a row: {rows}')
for name in ('alpha', 'beta'):
    if not re.search(r'\d+/\d+ · +\d+s( |$)', ends[name]):
        fail(f'no requests and time at the right edge: {ends[name]!r}')
if len({ends[name].index('/') for name in ('alpha', 'beta')}) != 1:
    fail(f'the numbers are not in one column: {rows}')
print('ok   each agent row ends with its requests and time, in columns')
tmux('send-keys', 'C-t')
wait_for('main › alpha')
print('ok   Ctrl+T opens the first child')
wait_for('task-alpha')
if 'task-beta' in '\n'.join(screen()):
    fail('the second child leaked into the first one\'s view')
print('ok   the opened child shows its own transcript only')
tmux('send-keys', 'C-t')
wait_for('main › beta')
wait_for('task-beta')
print('ok   Ctrl+T moves to the second child')
tmux('send-keys', 'Escape')
wait_for('To main')
if any('main › ' in line for line in screen()):
    fail('Esc did not leave the opened view')
print('ok   Esc returns to main')
wait_for('Both are in.', tries=120)
if len(REQUESTS) != 4:
    fail(f'expected 4 requests, saw {len(REQUESTS)}')
print('ok   both reports came back to the parent')
tmux('send-keys', 'C-c')
tmux('send-keys', 'C-c')
wait_for('exit=')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
print('subagent view: all ok')

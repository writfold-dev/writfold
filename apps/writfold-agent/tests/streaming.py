"""Two children run in parallel on the loopback provider; Ctrl+T opens the
first one's live transcript, Ctrl+T moves
to the second, Esc returns to main, and the parent still gets both reports.

    python3 subagent_view.py path/to/writfold-agent path/to/writfold

Exits 1 on the first failure.
"""

import ctypes
import fcntl
import http.server
import json
import os
import subprocess
import sys
import tempfile
import termios
import threading
import time

# These look at the shell's scrollback; the full screen is full_pty.py's.
os.environ['WRITFOLD_SCREEN'] = 'inline'
# The tmux server daemonizes: as its reaper this test stays an ancestor of the
# app, so Linux lets it read the app's threads and terminal when it fails.
if sys.platform == 'linux':
    ctypes.CDLL(None).prctl(36, 1)  # PR_SET_CHILD_SUBREAPER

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
GAP = 1.2
REQUESTS = []


def stream(words):
    """One response saying `words`, as a list of (bytes, pause after)."""
    head = TEXT.split('event: response.output_text.delta')[0]
    tail = 'event: response.output_text.done' + TEXT.split('event: response.output_text.done')[1]
    parts = [(head.encode(), 0)]
    said = ''.join(words)
    for word in words:
        data = json.dumps({'type': 'response.output_text.delta', 'item_id': 'msg_1',
                           'output_index': 0, 'content_index': 0, 'delta': word})
        parts.append((f'event: response.output_text.delta\ndata: {data}\n\n'.encode(), GAP))
    done = tail.replace('Café is open.', said)
    parts.append((done.encode(), 0))
    return parts


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        body = self.rfile.read(length).decode()
        REQUESTS.append(body)
        if 'function_call_output' in body:
            parts = stream(['Both ', 'are ', 'in.'])
        elif 'task-alpha' in body:
            parts = stream(['alpha is ', 'reading ', 'now'])
        elif 'task-beta' in body:
            parts = stream(['beta is ', 'reading ', 'too'])
        elif 'look at both' in body:
            parts = [(SPAWNS, 0)]
        else:
            parts = stream(['Line 92 ', 'falls back ', 'to 50.'])
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.send_header('Connection', 'close')
        self.end_headers()
        for data, pause in parts:
            self.wfile.write(data)
            self.wfile.flush()
            time.sleep(pause)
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


def app_pid():
    pane = tmux('display-message', '-p', '#{pane_pid}').strip()
    kids = subprocess.run(['ps', '-o', 'pid=', '--ppid', pane], capture_output=True, text=True)
    return next(iter(kids.stdout.split()), pane)


def proc(path):
    try:
        with open(path) as held:
            return held.read().strip()
    except OSError as why:
        return f'unread: {why.strerror}'


def threads(pid):
    for tid in sorted(os.listdir(f'/proc/{pid}/task'), key=int):
        task = f'/proc/{pid}/task/{tid}'
        for name in ('comm', 'wchan', 'syscall', 'stat'):
            print(f'{tid} {name}: {proc(f"{task}/{name}")}')


def unread(pid):
    """Bytes typed into the pane that the app has not read yet."""
    tty = os.open(f'/proc/{pid}/fd/0', os.O_RDONLY | os.O_NOCTTY | os.O_NONBLOCK)
    try:
        held = fcntl.ioctl(tty, termios.FIONREAD, bytes(4))
    finally:
        os.close(tty)
    return int.from_bytes(held, sys.byteorder)


def look(when, pid):
    print(f'--- {when}; unread bytes in the tty: {unread(pid)}')
    print('\n'.join(screen()))


def evidence():
    """What one screen cannot tell: whether the app was slow or stuck, whether
    Enter was read, and whether the engine got the prompt."""
    print('requests:', len(REQUESTS))
    path = f'{KB}/.git/writfold/journal/session-s-stream.jsonl'
    print('the journal holds "look at both":', 'look at both' in proc(path))
    pid = app_pid()
    print('app:', pid)
    print('unread bytes in the tty:', unread(pid))
    threads(pid)
    time.sleep(10)
    look('ten seconds later', pid)
    tmux('send-keys', 'Enter')
    time.sleep(3)
    look('after one more Enter', pid)
    tmux('send-keys', '-l', 'x')
    time.sleep(2)
    look('after one more key', pid)
    threads(pid)


def fail(what):
    print('FAIL:', what)
    print('\n'.join(screen()))
    evidence()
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
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-stream --model openai; '
     'echo "exit=$?"; sleep 120')
time.sleep(1.0)


def has(word):
    return any(word in line for line in screen())


tmux('send-keys', '-l', 'drip please')
tmux('send-keys', 'Enter')
wait_for('Line 92')
if has('to 50.'):
    fail('the whole reply was there at the first word')
if not has('writing') and not has('esc interrupt'):
    fail('the turn was not shown as running')
print('ok   main\'s first words are painted before its response ends')
wait_for('to 50.')
wait_for('done')
rows = [line for line in screen() if line.startswith('●') and 'Line 92' in line]
if rows != ['● Line 92 falls back to 50.']:
    fail(f'the painted reply is not the reply: {rows}')
print('ok   the finished text is the reply, once')
tmux('send-keys', '-l', 'look at both')
tmux('send-keys', 'Enter')
wait_for('ctrl+t child')
tmux('send-keys', 'C-t')
wait_for('main › alpha')
wait_for('alpha is')
if has('now') and not has('reading'):
    fail('words arrived out of order')
if has('beta is'):
    fail('the second child leaked into the first one\'s view')
if has('alpha is reading now'):
    fail('the child\'s whole reply was there at its first words')
print('ok   an opened child\'s words are painted as they arrive')
tmux('send-keys', 'Escape')
wait_for('Both are in.', tries=160)
if len(REQUESTS) != 5:
    fail(f'expected 6 requests, saw {len(REQUESTS)}')
journal = open(f'{KB}/.git/writfold/journal/session-s-stream.jsonl').read()
if '"Line 92 "' in journal or 'delta' in journal:
    fail('the journal holds a delta')
if journal.count('Line 92 falls back to 50.') != 1:
    fail('the journal does not hold the reply text exactly once')
print('ok   the journal holds the reply once, not the deltas')
tmux('send-keys', 'C-c')
tmux('send-keys', 'C-c')
wait_for('exit=')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
print('streaming: all ok')

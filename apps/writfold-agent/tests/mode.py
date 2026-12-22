"""The footer's mode and Shift+Tab (#550), through tmux.

    python3 mode.py path/to/writfold-agent path/to/writfold

A real session names its mode in the status line, `auto` to begin with.
Shift+Tab switches to `confirm` and back; the footer names the key; each
switch is a journaled event, so a replay holds it. Exits 1 on the first
failure.
"""
import http.server
import os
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
STREAMS = [open(os.path.join(FIXTURES, 'text.sse'), 'rb').read()]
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
    subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
    sys.exit(1)


def wait_for(word, tries=60):
    for _ in range(tries):
        time.sleep(0.25)
        if any(word in line for line in screen()):
            return
    fail(f'never showed: {word}')


tmux('new-session', '-d', '-x', '110', '-y', '40', '-c', KB, 'sh', '-c',
     f'OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} XDG_STATE_HOME={ROOT}/state '
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-mode --model openai; '
     'echo "exit=$?"; sleep 120')
time.sleep(1.2)


def status():
    return next((line for line in reversed(screen()) if line.startswith('│  ') and ('auto' in line or 'confirm' in line)), '')


def wait_status(word):
    for _ in range(40):
        time.sleep(0.25)
        if word in status():
            return
    fail(f'the status line never showed {word}: {status()!r}')


wait_status('auto')
print('ok   the status line says auto')
if 'shift+tab mode' not in '\n'.join(screen()):
    fail('the footer does not name shift+tab')
print('ok   the footer names shift+tab')
tmux('send-keys', 'BTab')
wait_status('confirm')
if 'auto' in status():
    fail('both modes are shown')
print('ok   shift+tab switches to confirm')
tmux('send-keys', 'BTab')
wait_status('auto')
print('ok   and back to auto')
tmux('send-keys', 'BTab')
wait_status('confirm')
tmux('send-keys', 'C-c')
tmux('send-keys', 'C-c')
wait_for('exit=')
journal = open(f'{KB}/.git/writfold/journal/session-s-mode.jsonl').read()
if journal.count('"mode"') < 3:
    fail('the journal does not hold the three mode switches')
print('ok   the journal holds each switch')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
print('mode: all ok')

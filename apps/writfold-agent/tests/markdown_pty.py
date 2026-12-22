"""An answer with markdown, through tmux.

    python3 markdown_pty.py path/to/writfold-agent path/to/writfold

The answer of the design's markdown frames arrives seven characters at a
time. What stands on the screen at the end is the laid-out answer, once:
no mark that bold or a fence replaces, the code behind its gutter with its
spaces, the table aligned. With `NO_COLOR` the marks stay. Exits 1 on the
first failure.
"""
import http.server
import json
import os
import subprocess
import sys
import tempfile
import threading
import time

# These look at the shell's scrollback; the full screen is full_pty.py's.
os.environ['WRITFOLD_SCREEN'] = 'inline'
os.environ.pop('NO_COLOR', None)

AGENT = os.path.abspath(sys.argv[1])
WRITFOLD = os.path.abspath(sys.argv[2])
HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, '..', 'src', 'provider', 'fixtures')
KEY = 'sk-test-PTY-SENTINEL-0123456789'
ROOT = tempfile.mkdtemp()
KB = os.path.join(ROOT, 'kb')
SOCK = os.path.join(ROOT, 's.sock')
ANSWER = open(os.path.join(HERE, '..', '..', '..', 'crates', 'writfold-harness-view', 'tests', 'tapes', 'answer.md')).read()
PIECE = 7


def events():
    """The recorded answer's events, with ANSWER in pieces for its text."""
    sent = False
    for event in open(os.path.join(FIXTURES, 'text.sse')).read().split('\n\n'):
        if 'output_text.delta' in event:
            for at in range(0, len(ANSWER) if not sent else 0, PIECE):
                data = {'type': 'response.output_text.delta', 'output_index': 0, 'delta': ANSWER[at:at + PIECE]}
                yield f'event: response.output_text.delta\ndata: {json.dumps(data)}\n\n'
            sent = True
        elif event.strip():
            yield event + '\n\n'


REQUESTS = []


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append((self.headers.get('Authorization'), self.rfile.read(length).decode()))
        self.send_response(200)
        self.send_header('Content-Type', 'text/event-stream')
        self.end_headers()
        for event in events():
            self.wfile.write(event.encode())
            self.wfile.flush()
            time.sleep(0.004)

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
     f'"{AGENT}" --kb "{KB}" --run {RUN} --session s-markdown --model openai; '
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


def answer():
    tmux('send-keys', '-l', 'what changed?')
    tmux('send-keys', 'Enter')
    wait_for('join_row(cells)`  The inverse')
    time.sleep(1)
    return [line.rstrip() for line in screen()]


def once(rows, want):
    if rows.count(want) != 1:
        fail(f'{rows.count(want)} times, not once: {want!r}')


wait_status('auto')
rows = answer()
for want in ('\u25cf What changed', '  1. `balance()` subtracts the debit for an account whose normal side is credit.',
             '     - `test_income_balance`', '  bash', '  \u2502 for f in tests/test_*.py; do',
             '  \u2502     python3 -m unittest "$f"'):
    once(rows, want)
if any('**' in line or '```' in line or '|---' in line for line in rows):
    fail('a mark that is drawn another way is on the screen')
print('ok   the answer is laid out as it arrived, once')
if '\x1b[1' not in tmux('capture-pane', '-p', '-e', '-S', '-200'):
    fail('nothing is bold')
print('ok   the heading is bold')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
print('markdown: all ok')

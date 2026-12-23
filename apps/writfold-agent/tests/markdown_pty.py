"""An answer with markdown, through tmux.

    python3 markdown_pty.py path/to/writfold-agent path/to/writfold

The answer of the design's markdown frames arrives seven characters at a
time. What stands on the screen at the end is the laid-out answer, once,
with the rows of the same answer arriving whole. In colour no backtick is
on the screen; with `NO_COLOR` every one in the text is. Exits 1 on the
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
# The size of the pieces the answer arrives in, set for each session.
PIECE = [7]


def events():
    """The recorded answer's events, with ANSWER in pieces for its text."""
    sent = False
    for event in open(os.path.join(FIXTURES, 'text.sse')).read().split('\n\n'):
        if 'output_text.delta' in event:
            for at in range(0, len(ANSWER) if not sent else 0, PIECE[0]):
                data = {'type': 'response.output_text.delta', 'output_index': 0, 'delta': ANSWER[at:at + PIECE[0]]}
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


def start(session, env):
    tmux('new-session', '-d', '-x', '110', '-y', '60', '-c', KB, 'sh', '-c',
         f'{env} OPENAI_API_KEY={KEY} OPENAI_BASE_URL={BASE} '
         f'XDG_STATE_HOME={ROOT}/state '
         f'"{AGENT}" --kb "{KB}" --run {RUN} --session {session} --model openai; '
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


def answer(session, piece, env=''):
    """The answer's rows on the screen, its pieces `piece` characters."""
    PIECE[0] = piece
    start(session, env)
    wait_status('auto')
    tmux('send-keys', '-l', 'what changed?')
    tmux('send-keys', 'Enter')
    wait_for('the rule is not written yet')
    time.sleep(1)
    rows = [line.rstrip() for line in screen()]
    first = next(i for i, row in enumerate(rows) if 'Why Auto still asks you' in row)
    last = next(i for i, row in enumerate(rows) if 'the rule is not written yet' in row)
    return rows[first:last + 1]


def close():
    subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
    time.sleep(0.3)


def once(rows, want):
    if rows.count(want) != 1:
        fail(f'{rows.count(want)} times, not once: {want!r}')


rows = answer('s-markdown', 7)
for want in ('\u25cf Why Auto still asks you \u2705', '  What each mode asks for',
             '  Operation          \u2502 Auto      \u2502 Confirm   \u2502 Held approvals',
             '  run, sandboxed     \u2502 automatic \u2502 asks      \u2502             14',
             '     - add origin to allow in .writfold/harness.toml', '  toml', '  \u2502 [publish]'):
    once(rows, want)
if not any(row.startswith('  \u258e An approval') for row in rows):
    fail('the quote has no bar')
if any(mark in row for row in rows for mark in ('**', '`', '|---', '](', '*unattended*', '# Why')):
    fail('a mark that is drawn another way is on the screen')
print('ok   the answer is laid out as it arrived, once, with no backtick')
painted = tmux('capture-pane', '-p', '-e', '-S', '-200')
for code, what in (('\x1b[1', 'bold'), ('\x1b[3', 'slanted')):
    if code not in painted:
        fail(f'nothing is {what}')
print('ok   the heading is bold and the emphasis slanted')
close()
whole = answer('s-whole', len(ANSWER))
if whole != rows:
    print('\n'.join(whole))
    fail('the rows of the pieces are not the rows of the whole text')
print('ok   in pieces and whole: the same rows')
close()
plain = answer('s-plain', 7, 'NO_COLOR=1')
ticks = sum(line.count('`') for line in ANSWER.splitlines() if not line.startswith('```'))
if sum(row.count('`') for row in plain) != ticks:
    fail(f'not all {ticks} backticks are on the screen')
print(f'ok   without colour all {ticks} backticks are on the screen')
close()
print('markdown: all ok')

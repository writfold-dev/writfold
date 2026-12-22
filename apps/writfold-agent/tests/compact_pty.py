"""A cut of the context on request (#854), through tmux.

    python3 compact_pty.py path/to/writfold-agent path/to/writfold

Against a server on this machine: `/compact` with nothing to drop changes
nothing; after long replies it asks for a summary with no tools, shows the
block and empties `ctx`; the next request holds the marker, the summary and
every prompt, and not the long replies; a second one at once drops nothing;
one whose summary fails is made without it. Exits 1 on the first failure.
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


class Handler(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get('Content-Length', '0'))
        REQUESTS.append((self.headers.get('Authorization'), self.rfile.read(length).decode()))
        SLOW.wait(20)
        if FAIL.is_set():
            self.send_response(400)
            self.send_header('Content-Length', '0')
            self.end_headers()
            return
        said = 'THE SUMMARY' if 'You write the summary' in REQUESTS[-1][1] else 'LONG ' + 'word ' * 12000
        stream = TEXT.replace('Caf\\u00e9 ', said).replace('is open.', ' end.').replace(
            'Café is open.', said + ' end.').encode()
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
SLOW = threading.Event()
FAIL = threading.Event()
SLOW.set()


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


start('one', f'--run {RUN} --session s-cut')
until_bar('one', 's-cut')
line('one', '/compact')
until('one', 'nothing to drop yet')
if REQUESTS:
    fail('a cut of nothing sent a request')
for n, words in enumerate(('First, never touch lib.', 'Second.', 'Third.'), 1):
    line('one', words)
    asked(n)
    for _ in range(60):
        if pane('one').count(' end.') >= n:
            break
        time.sleep(0.25)
    time.sleep(0.8)
line('one', '/compact keep the "why"')
until('one', 'context cut · asked by you')
until('one', 'derived, not evidence')
body = json.loads(REQUESTS[3][1])
if 'tools' in body or 'max_output_tokens' in body or body['store']:
    fail(f'the summary request must have no tools and no field the plan refuses: {list(body)}')
if 'keep the "why"' not in json.dumps(body['input'], ensure_ascii=False).replace('\\"', '"'):
    fail('the operator\'s words did not go with it')
print('ok   /compact asks for a summary with no tools, and shows the cut')
line('one', '/compact')
time.sleep(1)
if len(REQUESTS) != 4 or pane('one').count('context cut · asked by you') != 1:
    fail('a second cut at once dropped something')
line('one', 'Fourth.')
sent = [item.get('content') for item in asked(5)]
text = json.dumps(sent)
for want in ('[context cut]', 'derived, not evidence', 'THE SUMMARY', 'First, never touch lib.',
             'Second.', 'Third.', 'Fourth.'):
    if text.count(want) != 1:
        fail(f'the request after the cut must hold {want!r} once: {[str(s)[:80] for s in sent]}')
if text.count('LONG ') != 1:
    fail('the newest reply stays and the others go')
print('ok   the next request holds the marker, the summary and every prompt')
time.sleep(1.5)
FAIL.set()
line('one', '/compact')
until('one', 'no summary: ')
print('ok   a summary that fails does not stop a cut')
subprocess.call(['tmux', '-S', SOCK, 'kill-server'])
